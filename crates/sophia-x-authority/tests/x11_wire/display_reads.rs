// Requests client traces showed refused: RANDR 1.0 GetScreenInfo and
// VidMode GetGamma (t354, `xrandr --q1` and `xgamma`), XKB Bell (t313,
// `xwd` without -silent), and XKB GetIndicatorState (LibreOffice's X11
// backend after key events).

fn display_read_request(order: XByteOrder, major: u8, minor: u8, word: u32, len: usize) -> Vec<u8> {
    let mut out = vec![major, minor];
    push_u16(&mut out, order, u16::try_from(len / 4).unwrap());
    push_u32(&mut out, order, word);
    out.resize(len, 0);
    out
}

/// The one configuration there is: the root size at the primary output's
/// rate, unrotated, with the rate list libXrandr and xcb size from nInfo.
#[test]
fn screen_info_reports_the_root_at_the_primary_rate() {
    let mut fixture = RenderFixture::new();
    let topology = fixture.runtime.output_topology().clone();
    let root = topology.root_size().unwrap();
    let primary = topology.outputs.iter().find(|entry| entry.output == topology.primary).unwrap();
    let rate = u16::try_from((primary.refresh_millihz + 500) / 1000).unwrap();
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        fixture.sequence = 0;
        let bytes = display_read_request(order, X_RANDR_MAJOR_OPCODE, X_RANDR_GET_SCREEN_INFO_MINOR_OPCODE, X_SETUP_DEFAULT_ROOT, 8);
        let request = decode_x11_core_request(context(RenderFixture::NS, 993, order), &bytes).unwrap();
        let result = dispatch_x11_wire_request(
            dispatch_context(RenderFixture::NS, 7, order, X_RANDR_MAJOR_OPCODE),
            request,
            &mut fixture.runtime,
            &mut fixture.atoms,
            &mut fixture.properties,
        );
        let [XClientOutput::Reply(reply)] = result.outputs.as_slice() else {
            panic!("{order:?}: expected one reply, got {:?}", result.outputs);
        };
        let out = encode_x_client_reply(order, reply.clone());
        assert_eq!(out.len(), 44, "{order:?}");
        assert_eq!((out[0], out[1], read_u16(order, &out[2..4]), read_u32(order, &out[4..8])), (1, 1, 7, 3), "{order:?}");
        assert_eq!(read_u32(order, &out[8..12]), X_SETUP_DEFAULT_ROOT, "{order:?}");
        // nSizes, sizeID, rotation, rate, nInfo.
        let fields: Vec<u16> = [20, 22, 24, 26, 28].map(|at| read_u16(order, &out[at..at + 2])).into();
        assert_eq!(fields, [1, 0, 1, rate, 2], "{order:?}");
        let size: Vec<u16> = [32, 34].map(|at| read_u16(order, &out[at..at + 2])).into();
        assert_eq!(size, [u16::try_from(root.width).unwrap(), u16::try_from(root.height).unwrap()], "{order:?}");
        assert!(read_u16(order, &out[36..38]) > 0 && read_u16(order, &out[38..40]) > 0, "{order:?}: millimetres");
        assert_eq!([read_u16(order, &out[40..42]), read_u16(order, &out[42..44])], [1, rate], "{order:?}");
    }

    let result = fixture.send(&display_read_request(
        RenderFixture::ORDER,
        X_RANDR_MAJOR_OPCODE,
        X_RANDR_GET_SCREEN_INFO_MINOR_OPCODE,
        0x0020_01fc,
        8,
    ));
    assert_eq!(
        error_resource(&result),
        Some((XErrorCode::BadWindow, 0x0020_01fc, u16::from(X_RANDR_GET_SCREEN_INFO_MINOR_OPCODE)))
    );
}

/// Sophia applies no gamma, so it reports 1.0 (10000) on every channel.
#[test]
fn vidmode_gamma_is_one_on_every_channel_of_the_one_screen() {
    let mut fixture = RenderFixture::new();
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let bytes = display_read_request(order, X_XF86_VIDMODE_MAJOR_OPCODE, X_XF86_VIDMODE_GET_GAMMA_MINOR_OPCODE, 0, 32);
        let request = decode_x11_core_request(context(RenderFixture::NS, 994, order), &bytes).unwrap();
        let result = dispatch_x11_wire_request(
            dispatch_context(RenderFixture::NS, 8, order, X_XF86_VIDMODE_MAJOR_OPCODE),
            request,
            &mut fixture.runtime,
            &mut fixture.atoms,
            &mut fixture.properties,
        );
        let [XClientOutput::Reply(reply)] = result.outputs.as_slice() else {
            panic!("{order:?}: expected one reply, got {:?}", result.outputs);
        };
        let out = encode_x_client_reply(order, reply.clone());
        assert_eq!(out.len(), 32, "{order:?}");
        assert_eq!(read_u32(order, &out[4..8]), 0, "{order:?}");
        assert_eq!([8, 12, 16].map(|at| read_u32(order, &out[at..at + 4])), [10_000; 3], "{order:?}");
    }
    // Screen 1 does not exist.
    let mut bytes = display_read_request(RenderFixture::ORDER, X_XF86_VIDMODE_MAJOR_OPCODE, X_XF86_VIDMODE_GET_GAMMA_MINOR_OPCODE, 0, 32);
    bytes[4..6].copy_from_slice(&1u16.to_le_bytes());
    let result = fixture.send(&bytes);
    assert_eq!(
        error_resource(&result),
        Some((XErrorCode::BadValue, 1, u16::from(X_XF86_VIDMODE_GET_GAMMA_MINOR_OPCODE)))
    );
}

fn xkb_bell_request(
    order: XByteOrder,
    device: u16,
    class: u16,
    percent: i8,
    force_sound: bool,
    event_only: bool,
    window: u32,
) -> Vec<u8> {
    let mut out = vec![X_KEYBOARD_MAJOR_OPCODE, X_KEYBOARD_BELL_MINOR_OPCODE];
    push_u16(&mut out, order, 7);
    push_u16(&mut out, order, device);
    push_u16(&mut out, order, class);
    push_u16(&mut out, order, 0); // bell id
    out.extend_from_slice(&[percent as u8, u8::from(force_sound), u8::from(event_only), 0]);
    push_u16(&mut out, order, 0); // pitch
    push_u16(&mut out, order, 0); // duration
    push_u16(&mut out, order, 0);
    push_u32(&mut out, order, 0); // name
    push_u32(&mut out, order, window);
    out
}

/// XKB Bell answers nothing when valid, as core Bell does, and refuses in
/// Xorg's order otherwise.
#[test]
fn xkb_bell_is_silent_when_valid_and_refused_in_xorg_order() {
    let minor = u16::from(X_KEYBOARD_BELL_MINOR_OPCODE);
    let mut fixture = RenderFixture::new();
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let bytes = xkb_bell_request(order, 0x0100, 0x0300, -100, false, false, X_SETUP_DEFAULT_ROOT);
        assert!(
            matches!(
                decode_x11_core_request(context(RenderFixture::NS, 995, order), &bytes),
                Ok(XWireRequest::Xkb(XkbRequest::XkbBell { device_spec: 0x0100, bell_class: 0x0300, percent: -100, window, .. }))
                    if window == XResourceId::new(u64::from(X_SETUP_DEFAULT_ROOT), 1)
            ),
            "{order:?}"
        );
    }
    let order = RenderFixture::ORDER;
    for valid in [
        xkb_bell_request(order, 0x0100, 0, 0, false, false, 0),
        xkb_bell_request(order, 3, 5, 100, true, false, X_SETUP_DEFAULT_ROOT),
    ] {
        let result = fixture.send(&valid);
        assert!(result.outputs.is_empty(), "{:?}", result.outputs);
    }
    let cases = [
        (xkb_bell_request(order, 9, 0, 0, false, false, 0), (XErrorCode::BadValue, 9)),
        (xkb_bell_request(order, 0x0100, 7, 0, false, false, 0), (XErrorCode::BadValue, 7)),
        (xkb_bell_request(order, 0x0100, 0, 101, false, false, 0), (XErrorCode::BadValue, 101)),
        (xkb_bell_request(order, 0x0100, 0, 0, true, true, 0), (XErrorCode::BadMatch, 0)),
        (xkb_bell_request(order, 0x0100, 0, 0, false, false, 0x0020_01fb), (XErrorCode::BadWindow, 0x0020_01fb)),
        // The device is checked before the percent.
        (xkb_bell_request(order, 9, 0, 101, false, false, 0), (XErrorCode::BadValue, 9)),
    ];
    for (bytes, (code, value)) in cases {
        assert_eq!(error_resource(&fixture.send(&bytes)), Some((code, value, minor)));
    }
}

fn xkb_get_indicator_state_request(order: XByteOrder, device: u16, len: usize) -> Vec<u8> {
    let mut out = vec![X_KEYBOARD_MAJOR_OPCODE, X_KEYBOARD_GET_INDICATOR_STATE_MINOR_OPCODE];
    push_u16(&mut out, order, u16::try_from(len / 4).unwrap());
    push_u16(&mut out, order, device);
    out.resize(len, 0);
    out
}

/// XKB GetIndicatorState reports no indicator lit, matching the empty
/// indicator map. A device other than the core keyboard is BadValue, as for
/// GetCompatMap and GetIndicatorMap, which share `xkb_empty_device_reply`
/// (Xorg answers XKB's Keyboard error).
#[test]
fn xkb_get_indicator_state_reports_no_indicator_lit() {
    let minor = u16::from(X_KEYBOARD_GET_INDICATOR_STATE_MINOR_OPCODE);
    let mut fixture = RenderFixture::new();
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        for device in [0x0100u16, 3] {
            let bytes = xkb_get_indicator_state_request(order, device, 8);
            let request = decode_x11_core_request(context(RenderFixture::NS, 999, order), &bytes).unwrap();
            assert_eq!(
                request,
                XWireRequest::Xkb(XkbRequest::XkbGetIndicatorState { device_spec: device }),
                "{order:?}"
            );
            let result = dispatch_x11_wire_request(
                dispatch_context(RenderFixture::NS, 6, order, X_KEYBOARD_MAJOR_OPCODE),
                request,
                &mut fixture.runtime,
                &mut fixture.atoms,
                &mut fixture.properties,
            );
            let [XClientOutput::Reply(reply)] = result.outputs.as_slice() else {
                panic!("{order:?} device {device}: {:?}", result.outputs);
            };
            let out = encode_x_client_reply(order, reply.clone());
            assert_eq!(out.len(), 32, "{order:?}");
            assert_eq!((out[0], out[1], read_u16(order, &out[2..4])), (1, 3, 6), "{order:?}");
            assert_eq!(read_u32(order, &out[4..8]), 0, "{order:?}: no trailing data");
            assert!(out[8..].iter().all(|&byte| byte == 0), "{order:?}: no indicator lit");
        }
    }
    let order = RenderFixture::ORDER;
    assert_eq!(
        error_resource(&fixture.send(&xkb_get_indicator_state_request(order, 9, 8))),
        Some((XErrorCode::BadValue, 9, minor))
    );
    assert!(matches!(
        decode_x11_core_request(context(RenderFixture::NS, 999, order), &xkb_get_indicator_state_request(order, 3, 12)),
        Err(XWireParseError::InvalidLength { .. })
    ));
}

/// `xinput list-props` (t356): no device here has properties, and a device
/// this server does not list is XI's BadDevice.
#[test]
fn xi_list_properties_is_empty_for_listed_devices() {
    let minor = u16::from(X_INPUT_LIST_PROPERTIES_MINOR_OPCODE);
    let mut fixture = RenderFixture::new();
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        for device in [2u16, 3] {
            let mut bytes = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_LIST_PROPERTIES_MINOR_OPCODE];
            push_u16(&mut bytes, order, 2);
            push_u16(&mut bytes, order, device);
            push_u16(&mut bytes, order, 0);
            let request = decode_x11_core_request(context(RenderFixture::NS, 998, order), &bytes).unwrap();
            let result = dispatch_x11_wire_request(
                dispatch_context(RenderFixture::NS, 4, order, X_INPUT_MAJOR_OPCODE),
                request,
                &mut fixture.runtime,
                &mut fixture.atoms,
                &mut fixture.properties,
            );
            let [XClientOutput::Reply(reply)] = result.outputs.as_slice() else {
                panic!("{order:?} device {device}: {:?}", result.outputs);
            };
            let out = encode_x_client_reply(order, reply.clone());
            assert_eq!(out.len(), 32, "{order:?}");
            assert_eq!((out[0], out[1]), (1, X_INPUT_LIST_PROPERTIES_MINOR_OPCODE), "{order:?}");
            assert_eq!((read_u32(order, &out[4..8]), read_u16(order, &out[8..10])), (0, 0), "{order:?}");
        }
    }
    let mut bytes = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_LIST_PROPERTIES_MINOR_OPCODE];
    push_u16(&mut bytes, RenderFixture::ORDER, 2);
    push_u16(&mut bytes, RenderFixture::ORDER, 77);
    push_u16(&mut bytes, RenderFixture::ORDER, 0);
    assert_eq!(error_resource(&fixture.send(&bytes)), Some((XErrorCode::XiBadDevice, 77, minor)));
}

/// Chromium opens each device `ListInputDevices` returns. Every device here is
/// a master, which Xorg refuses with BadDevice, as it does an unknown id.
#[test]
fn xi1_open_device_is_bad_device_as_for_a_master_in_xorg() {
    let minor = u16::from(X_INPUT_OPEN_DEVICE_MINOR_OPCODE);
    let mut fixture = RenderFixture::new();
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        for device in [2u8, 3, 77] {
            let mut bytes = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_OPEN_DEVICE_MINOR_OPCODE];
            push_u16(&mut bytes, order, 2);
            bytes.extend_from_slice(&[device, 0, 0, 0]);
            let request = decode_x11_core_request(context(RenderFixture::NS, 998, order), &bytes).unwrap();
            let result = dispatch_x11_wire_request(
                dispatch_context(RenderFixture::NS, 4, order, X_INPUT_MAJOR_OPCODE),
                request,
                &mut fixture.runtime,
                &mut fixture.atoms,
                &mut fixture.properties,
            );
            let [XClientOutput::Error(error)] = result.outputs.as_slice() else {
                panic!("{order:?} device {device}: {:?}", result.outputs);
            };
            assert_eq!(
                (error.code, error.resource_id, error.major_code, error.minor_code),
                (XErrorCode::XiBadDevice, u32::from(device), X_INPUT_MAJOR_OPCODE, minor),
                "{order:?} device {device}"
            );
        }
    }
}
