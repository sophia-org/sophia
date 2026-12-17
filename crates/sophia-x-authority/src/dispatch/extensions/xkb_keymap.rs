// The XKB keymap replies GetKbdByName nests as well as answering alone:
// GetNames here, and the GetKbdByName assembly itself (t355).

/// GetNames for `which`: the parts this reduced keymap keeps, and zero
/// counts for the rest, so the reply is consistent for any mask.
fn xkb_names_reply(sequence: u16, which: u32, runtime: &XAuthorityRuntime, atoms: &mut XAtomTable) -> XClientReply {
    let config = runtime.xkb_keymap().config();
    let layout = if config.variant.is_empty() {
        config.layout.clone()
    } else {
        format!("{}({})", config.layout, config.variant)
    };
    let components = [
        (1, config.rules.clone()),
        (2, config.model.clone()),
        (4, layout.clone()),
        (8, layout),
        (16, "complete".to_owned()),
        (32, "complete".to_owned()),
    ];
    let present = which & 0x3fff;
    let component_atoms = components
        .iter()
        .filter(|(mask, _)| present & mask != 0)
        .filter_map(|(_, name)| atoms.intern(name, false).ok().flatten())
        .collect();
    let type_atoms: Vec<u32> = ["ONE_LEVEL", "TWO_LEVEL", "ALPHABETIC", "KEYPAD"]
        .iter()
        .filter_map(|name| atoms.intern(name, false).ok().flatten())
        .collect();
    // NAMED, NOT None. Two levels per type, matching the
    // numLevels XkbGetMap advertises. The spec permits atom
    // None for an unnamed level and we used to send it, which
    // is why a client that walks these names and asks the
    // server for each one -- xdotool does, through libxdo --
    // handed us None, got BadAtom, and was killed by libX11
    // for asking. A real server names them, so the case never
    // arose there. Falling back to the type's own atom keeps
    // one name per level even if interning is exhausted, so
    // the count can never disagree with the type count.
    const LEVEL_NAMES: [[&str; 2]; 4] = [
        ["Any", "Any"],
        ["Base", "Shift"],
        ["Base", "Caps"],
        ["Base", "Number"],
    ];
    let level_atoms: Vec<u32> = LEVEL_NAMES
        .iter()
        .zip(&type_atoms)
        .flat_map(|(names, type_atom)| {
            names.map(|name| {
                atoms
                    .intern(name, false)
                    .ok()
                    .flatten()
                    .unwrap_or(*type_atom)
            })
        })
        .collect();
    let key_names = (runtime.xkb_keymap().min_keycode()
        ..=runtime.xkb_keymap().max_keycode())
        .map(|keycode| {
            let name = format!("I{keycode:03}");
            let mut bytes = [0; 4];
            bytes.copy_from_slice(name.as_bytes());
            bytes
        })
        .collect();
    XClientReply::XkbGetNames {
        sequence,
        which: present,
        min_keycode: runtime.xkb_keymap().min_keycode(),
        max_keycode: runtime.xkb_keymap().max_keycode(),
        component_atoms,
        type_atoms,
        level_atoms,
        key_names,
    }
}

const XKB_GBN_TYPES: u16 = 1 << 0;
const XKB_GBN_COMPAT_MAP: u16 = 1 << 1;
const XKB_GBN_CLIENT_SYMBOLS: u16 = 1 << 2;
const XKB_GBN_SERVER_SYMBOLS: u16 = 1 << 3;
const XKB_GBN_INDICATOR_MAP: u16 = 1 << 4;
const XKB_GBN_KEY_NAMES: u16 = 1 << 5;
const XKB_GBN_GEOMETRY: u16 = 1 << 6;
const XKB_GBN_OTHER_NAMES: u16 = 1 << 7;
const XKB_GBN_SYMBOLS: u16 = XKB_GBN_CLIENT_SYMBOLS | XKB_GBN_SERVER_SYMBOLS;

/// What `ProcXkbGetKbdByName` reports for the current keymap when no names
/// are given and nothing loads: the components asked for, widened as Xorg
/// widens them (symbols bring key names, types and indicators with them),
/// OtherNames always, and nothing this keymap lacks. It has no geometry.
fn xkb_kbd_by_name_reported(want: u16, need: u16) -> u16 {
    let mut asked = want | need;
    if asked & XKB_GBN_SYMBOLS != 0 {
        asked |= XKB_GBN_KEY_NAMES | XKB_GBN_TYPES | XKB_GBN_INDICATOR_MAP;
    }
    (asked | XKB_GBN_OTHER_NAMES) & !XKB_GBN_GEOMETRY
}

/// GetKbdByName (t355), refused in Xorg's order: masks, device, a keymap
/// name. Any other name, or a load, asks for a keymap this server does not
/// compile, so it is answered as Xorg answers a keymap it cannot build:
/// nothing found, nothing reported. Otherwise the current keymap, each
/// component the same reply its own request gives.
fn xkb_get_kbd_by_name(
    context: XDispatchContext,
    (device_spec, need, want, load, keymap_named, component_named): (u16, u16, u16, bool, bool, bool),
    runtime: &XAuthorityRuntime,
    atoms: &mut XAtomTable,
) -> XDispatchResult {
    let error = |code, resource_id| XDispatchResult {
        response: None,
        outputs: vec![XClientOutput::Error(crate::XClientError {
            code,
            sequence: context.sequence,
            resource_id,
            minor_code: crate::X_KEYBOARD_GET_KBD_BY_NAME_MINOR_OPCODE.into(),
            major_code: context.major_opcode,
        })],
        metadata_candidates: Vec::new(),
    };
    if want & 0xff00 != 0 {
        return error(XErrorCode::BadValue, u32::from(want));
    }
    if need & 0xff00 != 0 {
        return error(XErrorCode::BadValue, u32::from(need));
    }
    // An unknown device is BadValue here, as for every XKB request: XKB's
    // own BadKeyboard has no error base in this server.
    if !matches!(device_spec, 0x0100 | 3) {
        return error(XErrorCode::BadValue, u32::from(device_spec));
    }
    if keymap_named {
        return error(XErrorCode::BadMatch, 0);
    }
    let keymap = runtime.xkb_keymap();
    let sequence = context.sequence;
    let reported = if load || component_named { 0 } else { xkb_kbd_by_name_reported(want, need) };
    let mut blocks = Vec::new();
    if reported & (XKB_GBN_TYPES | XKB_GBN_SYMBOLS) != 0 {
        let mut present = 0;
        if reported & (XKB_GBN_TYPES | XKB_GBN_CLIENT_SYMBOLS) != 0 {
            present |= 0x01; // key types
        }
        if reported & XKB_GBN_CLIENT_SYMBOLS != 0 {
            present |= 0x02 | 0x04; // key syms, modifier map
        }
        if reported & XKB_GBN_SERVER_SYMBOLS != 0 {
            present |= 0xf8; // XkbAllServerInfoMask
        }
        blocks.push(XClientReply::XkbGetMap {
            sequence,
            present,
            keysyms: runtime.keyboard_map().xkb_keysyms(),
            modifier_map: keymap.modifier_map(),
        });
    }
    if reported & XKB_GBN_COMPAT_MAP != 0 {
        blocks.push(XClientReply::XkbGetCompatMap { sequence, device_id: 3 });
    }
    if reported & XKB_GBN_INDICATOR_MAP != 0 {
        blocks.push(XClientReply::XkbGetIndicatorMap { sequence, device_id: 3 });
    }
    if reported & (XKB_GBN_KEY_NAMES | XKB_GBN_OTHER_NAMES) != 0 {
        let mut which = if reported & XKB_GBN_OTHER_NAMES != 0 { 0x3fff } else { 0 };
        if reported & XKB_GBN_KEY_NAMES != 0 {
            which |= 0x0200; // key names; this keymap has no aliases
        } else {
            which &= !0x0600;
        }
        // Key aliases are never reported: there are none to send.
        blocks.push(xkb_names_reply(sequence, which & !0x0400, runtime, atoms));
    }
    XDispatchResult {
        response: None,
        outputs: vec![XClientOutput::Reply(XClientReply::XkbGetKbdByName {
            sequence,
            min_keycode: keymap.min_keycode(),
            max_keycode: keymap.max_keycode(),
            // Every reported component but OtherNames was located, as in
            // Xorg's own reply (found 0x7f against reported 0xff).
            found: reported & !XKB_GBN_OTHER_NAMES,
            reported,
            blocks,
        })],
        metadata_candidates: Vec::new(),
    }
}
