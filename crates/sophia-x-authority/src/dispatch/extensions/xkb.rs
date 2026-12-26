fn dispatch_xkb_request(
    context: XDispatchContext,
    request: XWireRequest,
    runtime: &mut XAuthorityRuntime,
    atoms: &mut XAtomTable,
) -> XDispatchFamilyResult {
    if !matches!(
        &request,
            XWireRequest::Xkb(crate::XkbRequest::XkbUseExtension { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetMap { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetCompatMap { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetIndicatorState { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetIndicatorMap { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetState)
            | XWireRequest::Xkb(crate::XkbRequest::XkbLatchLockState { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetControls)
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetNames { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetDeviceInfo { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbBell { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbGetKbdByName { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbSelectEvents { .. })
            | XWireRequest::Xkb(crate::XkbRequest::XkbPerClientFlags { .. })
    ) {
        return Unhandled(request);
    }
    Handled(match request {
                XWireRequest::Xkb(crate::XkbRequest::XkbUseExtension { .. }) => XDispatchResult {
                    response: None,
                    outputs: vec![XClientOutput::Reply(XClientReply::XkbUseExtension {
                        sequence: context.sequence,
                        supported: true,
                        server_major: 1,
                        server_minor: 0,
                    })],
                    metadata_candidates: Vec::new(),
                },
                XWireRequest::Xkb(crate::XkbRequest::XkbGetMap { full, partial }) => {
                    // Preserve every component requested by the client. Components
                    // outside Sophia's reduced types/symbols/modifier map are valid
                    // empty sections, represented by their zero counts in the reply.
                    let present = full | partial;
                    XDispatchResult {
                        response: None,
                        outputs: vec![XClientOutput::Reply(XClientReply::XkbGetMap {
                            sequence: context.sequence,
                            present,
                            types: runtime.xkb_keymap().types().to_vec(),
                            keys: runtime.keyboard_map().xkb_keys().to_vec(),
                            modifier_map: runtime.xkb_keymap().modifier_map(),
                        })],
                        metadata_candidates: Vec::new(),
                    }
                }
                XWireRequest::Xkb(crate::XkbRequest::XkbGetCompatMap { device_spec }) => xkb_empty_device_reply(
                    context,
                    device_spec,
                    crate::X_KEYBOARD_GET_COMPAT_MAP_MINOR_OPCODE,
                    |sequence, device_id| XClientReply::XkbGetCompatMap {
                        sequence,
                        device_id,
                    },
                ),
                XWireRequest::Xkb(crate::XkbRequest::XkbGetIndicatorState { device_spec }) => xkb_empty_device_reply(
                    context,
                    device_spec,
                    crate::X_KEYBOARD_GET_INDICATOR_STATE_MINOR_OPCODE,
                    |sequence, device_id| XClientReply::XkbGetIndicatorState {
                        sequence,
                        device_id,
                    },
                ),
                XWireRequest::Xkb(crate::XkbRequest::XkbGetIndicatorMap { device_spec }) => xkb_empty_device_reply(
                    context,
                    device_spec,
                    crate::X_KEYBOARD_GET_INDICATOR_MAP_MINOR_OPCODE,
                    |sequence, device_id| XClientReply::XkbGetIndicatorMap {
                        sequence,
                        device_id,
                    },
                ),
                XWireRequest::Xkb(crate::XkbRequest::XkbGetState) => {
                    let state = runtime.input_authority_mut().pointer_query_state(context.namespace).mask;
                    XDispatchResult {
                        response: None,
                        outputs: vec![XClientOutput::Reply(XClientReply::XkbGetState {
                            sequence: context.sequence,
                            modifiers: state as u8,
                            group: crate::keyboard::x_state_group(state),
                        })],
                        metadata_candidates: Vec::new(),
                    }
                }
                XWireRequest::Xkb(crate::XkbRequest::XkbGetControls) => XDispatchResult {
                    response: None,
                    outputs: vec![XClientOutput::Reply(XClientReply::XkbGetControls {
                        sequence: context.sequence,
                        groups: u8::try_from(runtime.xkb_keymap().group_names().len()).unwrap_or(1),
                    })],
                    metadata_candidates: Vec::new(),
                },
                XWireRequest::Xkb(crate::XkbRequest::XkbGetNames { which }) => XDispatchResult {
                    response: None,
                    outputs: vec![XClientOutput::Reply(xkb_names_reply(context.sequence, which, runtime, atoms))],
                    metadata_candidates: Vec::new(),
                },
                XWireRequest::Xkb(crate::XkbRequest::XkbGetKbdByName {
                    device_spec,
                    need,
                    want,
                    load,
                    keymap_named,
                    component_named,
                }) => xkb_get_kbd_by_name(
                    context,
                    (device_spec, need, want, load, keymap_named, component_named),
                    runtime,
                    atoms,
                ),
                XWireRequest::Xkb(crate::XkbRequest::XkbBell {
                    device_spec,
                    bell_class,
                    percent,
                    force_sound,
                    event_only,
                    window,
                }) => {
                    // Checked in Xorg's order (ProcXkbBell). The device is the
                    // core keyboard or pointer, or their ids; an unknown one is
                    // BadValue, as GetDeviceInfo answers it here, because XKB's
                    // own BadKeyboard has no error base in this server.
                    const KBD_FEEDBACK_CLASS: u16 = 0;
                    const BELL_FEEDBACK_CLASS: u16 = 5;
                    const XKB_DFLT_XI_CLASS: u16 = 0x0300;
                    let minor = u16::from(crate::X_KEYBOARD_BELL_MINOR_OPCODE);
                    let error = |code, resource_id| {
                        Some(XClientOutput::Error(crate::XClientError {
                            code,
                            sequence: context.sequence,
                            resource_id,
                            minor_code: minor,
                            major_code: context.major_opcode,
                        }))
                    };
                    let output = if !matches!(device_spec, 0x0100 | 0x0200 | 2 | 3) {
                        error(XErrorCode::BadValue, u32::from(device_spec))
                    } else if !matches!(bell_class, KBD_FEEDBACK_CLASS | BELL_FEEDBACK_CLASS | XKB_DFLT_XI_CLASS) {
                        error(XErrorCode::BadValue, u32::from(bell_class))
                    } else if !(-100..=100).contains(&percent) {
                        error(XErrorCode::BadValue, percent as u32)
                    } else if force_sound && event_only {
                        error(XErrorCode::BadMatch, 0)
                    } else if window.local.raw() != 0
                        && let Err(refusal) = validate_window_or_root_access(runtime, context.namespace, window)
                    {
                        Some(XClientOutput::Error(x_error_from_runtime(
                            refusal,
                            context.sequence,
                            context.major_opcode,
                            minor,
                            u32::try_from(window.local.raw()).unwrap_or(0),
                        )))
                    } else {
                        // shortcut: nothing sounds and no XkbBellNotify is
                        // sent, as core Bell; add the event when a client is
                        // seen selecting BellNotify.
                        None
                    };
                    XDispatchResult {
                        response: None,
                        outputs: output.into_iter().collect(),
                        metadata_candidates: Vec::new(),
                    }
                }
                XWireRequest::Xkb(crate::XkbRequest::XkbGetDeviceInfo {
                    device_spec,
                    wanted,
                }) => {
                    const XKB_USE_CORE_KBD: u16 = 0x0100;
                    let outputs = if matches!(device_spec, XKB_USE_CORE_KBD | 3) {
                        vec![XClientOutput::Reply(XClientReply::XkbGetDeviceInfo {
                            sequence: context.sequence,
                            device_id: 3,
                            supported: 0,
                            unsupported: wanted,
                        })]
                    } else {
                        vec![XClientOutput::Error(crate::XClientError {
                            code: XErrorCode::BadValue,
                            sequence: context.sequence,
                            resource_id: u32::from(device_spec),
                            minor_code: crate::X_KEYBOARD_GET_DEVICE_INFO_MINOR_OPCODE.into(),
                            major_code: context.major_opcode,
                        })]
                    };
                    XDispatchResult {
                        response: None,
                        outputs,
                        metadata_candidates: Vec::new(),
                    }
                }
                XWireRequest::Xkb(crate::XkbRequest::XkbLatchLockState {
                    affect_mod_locks,
                    mod_locks,
                    lock_group,
                    group_lock,
                    affect_mod_latches,
                    mod_latches,
                    latch_group,
                    group_latch,
                }) => {
                    // SATISFIED WHEN THE STATE ASKED FOR ALREADY HOLDS, and
                    // refused when it does not, rather than accepted and
                    // dropped. XkbGetState reports no modifier latched or
                    // locked, so a request to be on the group the keyboard is
                    // on with nothing latched or locked -- what a client sends
                    // to put the keyboard in a known state before synthesising
                    // keys, which is how xdotool begins every type -- is
                    // already true and is answered by doing nothing. A group
                    // the keymap has not got is out of range. Another group it
                    // has, or a modifier held down, is a legal request, but the
                    // state is the seat's and a client does not change it:
                    // BadImplementation says that rather than pretending.
                    let groups = runtime.xkb_keymap().group_names().len();
                    let current = crate::keyboard::x_state_group(
                        runtime.input_authority_mut().pointer_query_state(context.namespace).mask,
                    );
                    let names_absent_group = (lock_group && usize::from(group_lock) >= groups)
                        || (latch_group && usize::from(group_latch) >= groups);
                    let sets_group =
                        (lock_group && group_lock != current) || (latch_group && group_latch != 0);
                    let sets_modifier = affect_mod_locks & mod_locks != 0
                        || affect_mod_latches & mod_latches != 0;
                    let refusal = if names_absent_group {
                        Some((XErrorCode::BadValue, u32::from(group_lock.max(
                            u8::try_from(group_latch).unwrap_or(u8::MAX),
                        ))))
                    } else if sets_group || sets_modifier {
                        Some((XErrorCode::BadImplementation, 0))
                    } else {
                        None
                    };
                    XDispatchResult {
                        response: None,
                        outputs: refusal.map_or_else(Vec::new, |(code, resource_id)| {
                            vec![XClientOutput::Error(crate::XClientError {
                                code,
                                sequence: context.sequence,
                                resource_id,
                                minor_code: crate::X_KEYBOARD_LATCH_LOCK_STATE_MINOR_OPCODE.into(),
                                major_code: context.major_opcode,
                            })]
                        }),
                        metadata_candidates: Vec::new(),
                    }
                }
                XWireRequest::Xkb(crate::XkbRequest::XkbSelectEvents { .. }) => XDispatchResult {
                    response: None,
                    outputs: Vec::new(),
                    metadata_candidates: Vec::new(),
                },
                XWireRequest::Xkb(crate::XkbRequest::XkbPerClientFlags { change, value }) => XDispatchResult {
                    response: None,
                    outputs: vec![XClientOutput::Reply(XClientReply::XkbPerClientFlags {
                        sequence: context.sequence,
                        supported: change,
                        value: value & change,
                    })],
                    metadata_candidates: Vec::new(),
                },
        _ => unreachable!("request family checked before dispatch"),
    })
}
