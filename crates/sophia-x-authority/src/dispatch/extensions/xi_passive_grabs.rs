// XI2 passive grabs (t356), admitted by a GTK3 drag-and-drop trace: GTK grabs
// Escape, the arrows and space on the root window with XIPassiveGrabDevice
// while a drag runs. Button and keycode grabs share the core passive-grab
// lists, carrying the XI2 mask into the active grab they become. Validation
// order and reply statuses follow Xorg's Xi/xipassivegrab.c.

const XI_GRAB_TYPE_BUTTON: u8 = 0;
const XI_GRAB_TYPE_KEYCODE: u8 = 1;
const XI_GRAB_TYPE_TOUCH_BEGIN: u8 = 4;
const XI_GRAB_TYPE_LAST: u8 = 6;
const XI_GRAB_MODE_TOUCH: u8 = 2;
const XI_ANY_MODIFIER: u32 = 1 << 31;
const XI_ALREADY_GRABBED: u8 = 1;
/// XI2.4's last event, `XI_GestureSwipeEnd`; a mask bit above it is BadValue.
const XI_LAST_EVENT: u32 = 32;

fn xi_value_error(context: XDispatchContext, value: u32, minor: u8) -> XDispatchResult {
    xi_error(context, XErrorCode::BadValue, value, minor)
}

fn xi_error(context: XDispatchContext, code: XErrorCode, value: u32, minor: u8) -> XDispatchResult {
    XDispatchResult {
        response: None,
        outputs: vec![XClientOutput::Error(crate::XClientError {
            code,
            sequence: context.sequence,
            resource_id: value,
            minor_code: u16::from(minor),
            major_code: context.major_opcode,
        })],
        metadata_candidates: Vec::new(),
    }
}

/// `None` for a device Xorg would find; otherwise the refusal. The source
/// pointer is refused as XIGrabDevice refuses it: a grab on it would detach
/// it from the Engine-owned route.
fn xi_passive_device_refusal(
    context: XDispatchContext,
    device_id: u16,
    minor: u8,
) -> Option<XDispatchResult> {
    match device_id {
        0 | 1 | crate::X_INPUT_MASTER_POINTER_ID | crate::X_INPUT_MASTER_KEYBOARD_ID => None,
        crate::X_INPUT_POINTER_SOURCE_ID => Some(xi_device_error(
            context,
            device_id,
            XErrorCode::BadAccess,
            minor,
        )),
        _ => Some(xi_device_error(context, device_id, XErrorCode::XiBadDevice, minor)),
    }
}

/// The checks both requests share, before any window lookup.
fn xi_passive_type_refusal(
    context: XDispatchContext,
    grab_type: u8,
    detail: u32,
    minor: u8,
) -> Option<XDispatchResult> {
    if grab_type > XI_GRAB_TYPE_LAST {
        return Some(xi_value_error(context, u32::from(grab_type), minor));
    }
    if grab_type > XI_GRAB_TYPE_KEYCODE && detail != 0 {
        return Some(xi_value_error(context, detail, minor));
    }
    None
}

fn xi_window_refusal(
    context: XDispatchContext,
    runtime: &XAuthorityRuntime,
    window: XResourceId,
    minor: u8,
) -> Option<XDispatchResult> {
    validate_window_or_root_access(runtime, context.namespace, window)
        .err()
        .map(|error| XDispatchResult {
            response: None,
            outputs: vec![XClientOutput::Error(x_error_from_runtime(
                error,
                context.sequence,
                context.major_opcode,
                u16::from(minor),
                u32::try_from(window.local.raw()).unwrap_or(0),
            ))],
            metadata_candidates: Vec::new(),
        })
}

/// An XI2 modifier set as the core lists store it. XIAnyModifier is the
/// wildcard. Xorg keeps a literal AnyModifier (0x8000) as an exact value
/// that never matches; here it is the wildcard too.
fn xi_core_modifiers(modifiers: u32) -> Option<u16> {
    match modifiers {
        XI_ANY_MODIFIER | 0x8000 => Some(crate::X_ANY_MODIFIER),
        value if value & !0xff == 0 => u16::try_from(value).ok(),
        _ => None,
    }
}

struct XiPassiveGrab {
    window: XResourceId,
    cursor: Option<XResourceId>,
    detail: u32,
    device_id: u16,
    grab_type: u8,
    grab_mode: u8,
    paired_device_mode: u8,
    owner_events: u8,
    event_mask: Vec<u32>,
    modifiers: Vec<u32>,
}

fn xi_passive_grab_device(
    context: XDispatchContext,
    grab: XiPassiveGrab,
    runtime: &mut XAuthorityRuntime,
) -> XDispatchResult {
    let minor = crate::X_INPUT_PASSIVE_GRAB_DEVICE_MINOR_OPCODE;
    if let Some(refusal) = xi_passive_device_refusal(context, grab.device_id, minor)
        .or_else(|| xi_passive_type_refusal(context, grab.grab_type, grab.detail, minor))
    {
        return refusal;
    }
    if grab.grab_type == XI_GRAB_TYPE_TOUCH_BEGIN
        && (grab.grab_mode != XI_GRAB_MODE_TOUCH || grab.paired_device_mode != 1)
    {
        return xi_value_error(context, u32::from(grab.grab_mode), minor);
    }
    let invalid_bit = grab.event_mask.iter().enumerate().find_map(|(word, bits)| {
        (0..32)
            .map(|bit| word as u32 * 32 + bit)
            .find(|event| *event > XI_LAST_EVENT && bits & (1 << (event % 32)) != 0)
    });
    if let Some(event) = invalid_bit {
        return xi_value_error(context, event, minor);
    }
    // CheckGrabValues: each mode Sync, Async or Touch; owner_events a bool.
    for value in [grab.grab_mode, grab.paired_device_mode] {
        if value > XI_GRAB_MODE_TOUCH {
            return xi_value_error(context, u32::from(value), minor);
        }
    }
    if grab.owner_events > 1 {
        return xi_value_error(context, u32::from(grab.owner_events), minor);
    }
    if let Some(cursor) = grab.cursor
        && runtime
            .validate_cursor_access(context.namespace, cursor)
            .is_err()
    {
        let id = u32::try_from(cursor.local.raw()).unwrap_or(0);
        return xi_error(context, XErrorCode::BadCursor, id, minor);
    }
    if let Some(refusal) = xi_window_refusal(context, runtime, grab.window, minor) {
        return refusal;
    }
    // Xorg reads the modes by the device's class: a keyboard's own mode is
    // grab_mode. The two wildcard devices are not keyboards.
    let keyboard_device = grab.device_id == crate::X_INPUT_MASTER_KEYBOARD_ID;
    let (pointer_mode, keyboard_mode) = if keyboard_device {
        (grab.paired_device_mode, grab.grab_mode)
    } else {
        (grab.grab_mode, grab.paired_device_mode)
    };
    let mut xi_event_mask = [0; 8];
    for (target, source) in xi_event_mask.iter_mut().zip(&grab.event_mask) {
        *target = *source;
    }
    let mut failed = Vec::new();
    for &raw in &grab.modifiers {
        // Xorg pretends every detail above 255 is already grabbed.
        if grab.detail > 255 {
            failed.push((raw, XI_ALREADY_GRABBED));
            continue;
        }
        let Some(modifiers) = xi_core_modifiers(raw) else {
            // The grabs for earlier modifiers stay, as in Xorg.
            return xi_value_error(context, raw, minor);
        };
        let class_matches = match grab.grab_type {
            XI_GRAB_TYPE_BUTTON => grab.device_id != crate::X_INPUT_MASTER_KEYBOARD_ID,
            XI_GRAB_TYPE_KEYCODE => grab.device_id != crate::X_INPUT_MASTER_POINTER_ID,
            _ => {
                // shortcut: Enter, FocusIn, touch and gesture grabs are not
                // implemented, so each is reported as held by another client,
                // Xorg's own answer for an ungrabbable detail. Implement when
                // a client trace needs one.
                failed.push((raw, XI_ALREADY_GRABBED));
                continue;
            }
        };
        if !class_matches {
            // Xorg writes GrabKey's / GrabButton's BadMatch as the status.
            failed.push((raw, 8));
            continue;
        }
        if pointer_mode == XI_GRAB_MODE_TOUCH || keyboard_mode == XI_GRAB_MODE_TOUCH {
            failed.push((raw, XI_ALREADY_GRABBED));
            continue;
        }
        let passive = crate::XPassiveInputGrab {
            owner: context.client_id,
            window: grab.window,
            detail: grab.detail as u8,
            modifiers,
            owner_events: grab.owner_events != 0,
            pointer_mode,
            keyboard_mode,
            event_mask: 0,
            xi_event_mask,
            xi_event_mask_words: grab.event_mask.len() as u8,
        };
        let mut authority = runtime.input_authority_mut();
        let result = if grab.grab_type == XI_GRAB_TYPE_BUTTON {
            authority.grab_button(context.namespace, passive)
        } else {
            authority.grab_key(context.namespace, passive)
        };
        if result.is_err() {
            // Xorg writes AddPassiveGrabToList's BadAccess as the status.
            failed.push((raw, 10));
        }
    }
    XDispatchResult {
        response: None,
        outputs: vec![XClientOutput::Reply(XClientReply::XiPassiveGrabDevice {
            sequence: context.sequence,
            failed,
        })],
        metadata_candidates: Vec::new(),
    }
}

fn xi_passive_ungrab_device(
    context: XDispatchContext,
    (window, detail, device_id, grab_type, modifiers): (XResourceId, u32, u16, u8, Vec<u32>),
    runtime: &mut XAuthorityRuntime,
) -> XDispatchResult {
    let minor = crate::X_INPUT_PASSIVE_UNGRAB_DEVICE_MINOR_OPCODE;
    // An ungrab on the source pointer finds nothing; only unknown ids refuse.
    let device_refusal = (device_id != crate::X_INPUT_POINTER_SOURCE_ID)
        .then(|| xi_passive_device_refusal(context, device_id, minor))
        .flatten();
    if let Some(refusal) = device_refusal
        .or_else(|| xi_passive_type_refusal(context, grab_type, detail, minor))
    {
        return refusal;
    }
    if detail > 255 {
        return xi_value_error(context, detail, minor);
    }
    if let Some(refusal) = xi_window_refusal(context, runtime, window, minor) {
        return refusal;
    }
    let mut core = Vec::with_capacity(modifiers.len());
    for raw in modifiers {
        // Unlike the grab, Xorg refuses a literal AnyModifier here.
        match xi_core_modifiers(raw) {
            Some(value) if raw != 0x8000 => core.push(value),
            _ => return xi_value_error(context, raw, minor),
        }
    }
    let mut authority = runtime.input_authority_mut();
    // shortcut: the core lists do not record which protocol made a grab, so
    // this also removes the same client's core grab of the same pattern.
    // Record the level if a client is seen mixing the two.
    for modifiers in core {
        match grab_type {
            XI_GRAB_TYPE_BUTTON => authority.ungrab_button(
                context.namespace,
                context.client_id,
                window,
                detail as u8,
                modifiers,
            ),
            XI_GRAB_TYPE_KEYCODE => authority.ungrab_key(
                context.namespace,
                context.client_id,
                window,
                detail as u8,
                modifiers,
            ),
            _ => {}
        }
    }
    XDispatchResult {
        response: None,
        outputs: Vec::new(),
        metadata_candidates: Vec::new(),
    }
}
