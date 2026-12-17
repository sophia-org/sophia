// XIGrabDevice on the master keyboard (t356). GTK3 menus and popups grab
// device 3 beside the pointer, with XI2 events 2..=10 selected (Xvfb trace,
// ~/.local/state/sophia-x11-gaps/reference-traces/gtk3-menu-v4.xscope).
// Sophia used to answer every grab of a device other than 2 with status 3.

fn xi_grab_device_request(
    order: XByteOrder,
    window: u32,
    device: u16,
    (grab_mode, paired_mode): (u8, u8),
    mask: &[u32],
) -> Vec<u8> {
    let mut out = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_GRAB_DEVICE_MINOR_OPCODE];
    push_u16(&mut out, order, u16::try_from(6 + mask.len()).unwrap());
    push_u32(&mut out, order, window);
    push_u32(&mut out, order, 0); // time
    push_u32(&mut out, order, 0); // cursor
    push_u16(&mut out, order, device);
    out.extend_from_slice(&[grab_mode, paired_mode, 0, 0]);
    push_u16(&mut out, order, u16::try_from(mask.len()).unwrap());
    for word in mask {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out
}

fn ungrab_device_request(order: XByteOrder, device: u16) -> Vec<u8> {
    let mut out = vec![X_INPUT_MAJOR_OPCODE, X_INPUT_UNGRAB_DEVICE_MINOR_OPCODE];
    push_u16(&mut out, order, 3);
    push_u32(&mut out, order, 0);
    push_u16(&mut out, order, device);
    push_u16(&mut out, order, 0);
    out
}

fn grab_status(order: XByteOrder, result: &XDispatchResult) -> u8 {
    let [XClientOutput::Reply(reply)] = result.outputs.as_slice() else {
        panic!("{order:?}: {:?}", result.outputs);
    };
    let out = encode_x_client_reply(order, reply.clone());
    assert_eq!(out.len(), 32);
    // xXIGrabDeviceReply: the minor opcode in byte 1, the status in byte 8.
    assert_eq!((out[0], out[1]), (1, X_INPUT_GRAB_DEVICE_MINOR_OPCODE));
    out[8]
}

#[test]
fn gtk_menu_keyboard_grab_is_granted_with_its_xi2_mask() {
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let mut fixture = RenderFixture::new();
        // GTK's keyboard request as traced, sync keyboard to tell modes apart.
        let grab = xi_grab_device_request(order, ROOT, 3, (0, 1), &[0x7fc, 0]);
        assert_eq!(grab.len(), 32);
        assert_eq!(grab_status(order, &send_as(&mut fixture, order, 1, &grab)), 0, "{order:?}");
        let active = fixture
            .runtime
            .input_authority_mut()
            .keyboard_grab(RenderFixture::NS)
            .expect("keyboard grabbed");
        assert_eq!((active.owner, active.window.local.raw()), (1, u64::from(ROOT)));
        assert_eq!(active.event_mask, 0);
        assert!(active.selects_xi_event(2) && active.selects_xi_event(3), "{order:?}");
        assert!(!active.selects_xi_event(11), "{order:?}");
        // Wire byte 18 is the keyboard's own mode for a keyboard grab.
        assert_eq!((active.keyboard_mode, active.pointer_mode), (0, 1), "{order:?}");

        // Another client: AlreadyGrabbed. The owner may grab again.
        assert_eq!(grab_status(order, &send_as(&mut fixture, order, 2, &grab)), 1, "{order:?}");
        assert_eq!(grab_status(order, &send_as(&mut fixture, order, 1, &grab)), 0, "{order:?}");
        // The pointer grab GTK sends with it is unaffected.
        let pointer = xi_grab_device_request(order, ROOT, 2, (1, 1), &[0xf800_01f0, 1]);
        assert_eq!(grab_status(order, &send_as(&mut fixture, order, 1, &pointer)), 0, "{order:?}");

        // XIUngrabDevice 3 releases it; then the other client's grab succeeds.
        assert!(send_as(&mut fixture, order, 1, &ungrab_device_request(order, 3)).outputs.is_empty());
        assert_eq!(fixture.runtime.input_authority_mut().keyboard_grab(RenderFixture::NS).map(|g| g.owner), None);
        assert_eq!(grab_status(order, &send_as(&mut fixture, order, 2, &grab)), 0, "{order:?}");

        // A window that does not exist: GrabNotViewable, as for the pointer.
        let bad = xi_grab_device_request(order, 0x00de_ad00, 3, (1, 1), &[0x0c]);
        assert_eq!(grab_status(order, &send_as(&mut fixture, order, 3, &bad)), 3, "{order:?}");
        // Devices other than the two masters still answer 3.
        let other = xi_grab_device_request(order, ROOT, 7, (1, 1), &[0x0c]);
        assert_eq!(grab_status(order, &send_as(&mut fixture, order, 3, &other)), 3, "{order:?}");
    }
}
