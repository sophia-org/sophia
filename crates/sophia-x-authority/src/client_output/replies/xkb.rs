fn encode_xkb_reply(
    byte_order: XByteOrder,
    reply: XClientReply,
) -> Result<Vec<u8>, XClientReply> {
    if !matches!(
        &reply,
            XClientReply::XkbUseExtension { .. }
            | XClientReply::XkbGetMap { .. }
            | XClientReply::XkbGetCompatMap { .. }
            | XClientReply::XkbGetIndicatorState { .. }
            | XClientReply::XkbGetIndicatorMap { .. }
            | XClientReply::XkbGetState { .. }
            | XClientReply::XkbGetControls { .. }
            | XClientReply::XkbGetNames { .. }
            | XClientReply::XkbGetDeviceInfo { .. }
            | XClientReply::XkbPerClientFlags { .. }
    ) {
        return Err(reply);
    }
    Ok(match reply {
                XClientReply::XkbUseExtension {
                    sequence,
                    supported,
                    server_major,
                    server_minor,
                } => {
                    let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN];
                    write_reply_header(byte_order, &mut out, sequence, 0);
                    out[1] = u8::from(supported);
                    put_u16(byte_order, &mut out[8..10], server_major);
                    put_u16(byte_order, &mut out[10..12], server_minor);
                    out
                }
                XClientReply::XkbGetMap {
                    sequence,
                    present,
                    types,
                    keys,
                    modifier_map,
                } => encode_xkb_map(byte_order, sequence, present, &types, &keys, &modifier_map),
                XClientReply::XkbGetCompatMap {
                    sequence,
                    device_id,
                } => {
                    // No symbol interpretations, and all four groups' modifier
                    // maps, empty -- as Xorg sends them (groups = AllGroups).
                    // libX11 refuses a compat map with no body at all, which
                    // fails XkbGetCompatMap and every GetKbdByName nesting it.
                    let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN + 16];
                    write_reply_header(byte_order, &mut out, sequence, 4);
                    out[1] = device_id;
                    out[8] = 0x0f;
                    out
                }
                // No indicator is lit: the indicator map is empty, so state stays 0.
                XClientReply::XkbGetIndicatorState {
                    sequence,
                    device_id,
                } => {
                    let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN];
                    write_reply_header(byte_order, &mut out, sequence, 0);
                    out[1] = device_id;
                    out
                }
                XClientReply::XkbGetIndicatorMap {
                    sequence,
                    device_id,
                } => {
                    let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN];
                    write_reply_header(byte_order, &mut out, sequence, 0);
                    out[1] = device_id;
                    out
                }
                XClientReply::XkbGetState {
                    sequence,
                    modifiers,
                    group,
                } => {
                    let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN];
                    write_reply_header(byte_order, &mut out, sequence, 0);
                    out[1] = 3;
                    out[8] = modifiers;
                    out[9] = modifiers;
                    out[12] = group;
                    out[13] = group; // locked, as StateNotify reports it
                    out[18..23].fill(modifiers);
                    out
                }
                XClientReply::XkbGetControls { sequence, groups } => {
                    let mut out = vec![0; 92];
                    write_reply_header(byte_order, &mut out[..32], sequence, 15);
                    out[1] = 3;
                    out[9] = groups;
                    put_u16(
                        byte_order,
                        &mut out[20..22],
                        crate::XKB_DEFAULT_REPEAT_DELAY_MSEC,
                    );
                    put_u16(
                        byte_order,
                        &mut out[22..24],
                        crate::XKB_DEFAULT_REPEAT_INTERVAL_MSEC,
                    );
                    out
                }
                XClientReply::XkbGetNames {
                    sequence,
                    which,
                    min_keycode,
                    max_keycode,
                    component_atoms,
                    type_atoms,
                    level_counts,
                    level_atoms,
                    group_atoms,
                    key_names,
                } => {
                    let mut body = Vec::new();
                    for atom in component_atoms {
                        push_u32(byte_order, &mut body, atom);
                    }
                    if which & 0x40 != 0 {
                        for atom in &type_atoms {
                            push_u32(byte_order, &mut body, *atom);
                        }
                    }
                    if which & 0x80 != 0 {
                        // The count for each type must match the numLevels advertised
                        // by XkbGetMap; omitting the level slots makes the two replies
                        // structurally inconsistent and strict xkbcommon rejects the
                        // entire keymap. The names themselves are real atoms rather
                        // than None, because a client is entitled to ask the server
                        // what each one is called and being handed None is fatal to it.
                        body.extend_from_slice(&level_counts);
                        body.resize(padded_len(body.len()), 0);
                        for atom in &level_atoms {
                            push_u32(byte_order, &mut body, *atom);
                        }
                    }
                    if which & 0x1000 != 0 {
                        for atom in &group_atoms {
                            push_u32(byte_order, &mut body, *atom);
                        }
                    }
                    if which & 0x200 != 0 {
                        for name in &key_names {
                            body.extend_from_slice(name);
                        }
                    }
                    let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN];
                    write_reply_header(
                        byte_order,
                        &mut out,
                        sequence,
                        u32::try_from(body.len() / 4).unwrap_or(u32::MAX),
                    );
                    out[1] = 3;
                    put_u32(byte_order, &mut out[8..12], which);
                    out[12] = min_keycode;
                    out[13] = max_keycode;
                    out[14] = u8::try_from(type_atoms.len()).unwrap_or(u8::MAX);
                    if which & 0x1000 != 0 {
                        // One bit for each group that has a name.
                        out[15] = (1 << group_atoms.len().min(4)) - 1;
                    }
                    out[18] = min_keycode;
                    out[19] = u8::try_from(key_names.len()).unwrap_or(u8::MAX);
                    put_u16(
                        byte_order,
                        &mut out[26..28],
                        u16::try_from(level_atoms.len()).unwrap_or(u16::MAX),
                    );
                    out.extend_from_slice(&body);
                    out
                }
                XClientReply::XkbGetDeviceInfo {
                    sequence,
                    device_id,
                    supported,
                    unsupported,
                } => {
                    let mut out = vec![0; 36];
                    write_reply_header(byte_order, &mut out[..32], sequence, 1);
                    out[1] = device_id;
                    put_u16(byte_order, &mut out[10..12], supported);
                    put_u16(byte_order, &mut out[12..14], unsupported);
                    out[21] = 1;
                    out
                }
                XClientReply::XkbPerClientFlags {
                    sequence,
                    supported,
                    value,
                } => {
                    let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN];
                    write_reply_header(byte_order, &mut out, sequence, 0);
                    out[1] = 3;
                    put_u32(byte_order, &mut out[8..12], supported);
                    put_u32(byte_order, &mut out[12..16], value);
                    out
                }
        _ => unreachable!("reply family checked before encoding"),
    })
}

fn encode_xkb_map(
    byte_order: XByteOrder,
    sequence: u16,
    present: u16,
    types: &[crate::XkbKeyType],
    keys: &[crate::XkbKeyGroups],
    modifier_map: &[(u8, u8)],
) -> Vec<u8> {
    let include_types = present & 1 != 0;
    let include_syms = present & 2 != 0;
    let include_modmap = present & 0x04 != 0;
    let count = |length: usize| u8::try_from(length).unwrap_or(u8::MAX);
    let mut body = Vec::new();
    if include_types {
        for key_type in types {
            let preserves = key_type.entries.iter().any(|entry| entry.preserve != 0);
            body.extend_from_slice(&[key_type.modifiers, key_type.modifiers]);
            push_u16(byte_order, &mut body, 0);
            body.extend_from_slice(&[
                count(key_type.levels.len()),
                count(key_type.entries.len()),
                u8::from(preserves),
                0,
            ]);
            for entry in &key_type.entries {
                body.extend_from_slice(&[1, entry.modifiers, entry.level, entry.modifiers]);
                body.extend_from_slice(&[0; 4]);
            }
            if preserves {
                for entry in &key_type.entries {
                    body.extend_from_slice(&[entry.preserve, entry.preserve, 0, 0]);
                }
            }
        }
    }
    let mut total_syms = 0u16;
    if include_syms {
        for groups in keys {
            // Every group takes the width of the widest. The group count is
            // the low part of groupInfo; its zero top bits mean a group out
            // of range wraps, as it does in xkbcommon.
            let width = groups.iter().map(|group| group.keysyms.len()).max().unwrap_or(0);
            let syms = u16::try_from(width * groups.len()).unwrap_or(u16::MAX);
            let mut types = [0; 4];
            for (index, group) in types.iter_mut().zip(groups) {
                *index = group.key_type;
            }
            body.extend_from_slice(&types);
            body.extend_from_slice(&[count(groups.len()), count(width)]);
            push_u16(byte_order, &mut body, syms);
            for group in groups {
                for level in 0..width {
                    let keysym = group.keysyms.get(level).copied().unwrap_or(0);
                    push_u32(byte_order, &mut body, keysym);
                }
            }
            total_syms = total_syms.saturating_add(syms);
        }
    }
    if present & 0x10 != 0 {
        // One zero action-count byte for every key in the advertised
        // keycode range. No action records follow those counts.
        body.resize(body.len().saturating_add(keys.len()), 0);
        body.resize(padded_len(body.len()), 0);
    }
    if include_modmap {
        for (keycode, modifiers) in modifier_map {
            body.extend_from_slice(&[*keycode, *modifiers]);
        }
        body.resize(padded_len(body.len()), 0);
    }
    let fixed_extra_len = 8usize;
    let reply_units =
        u32::try_from((fixed_extra_len + body.len()) / 4).expect("bounded XKB map reply length");
    let mut out = vec![0; 40];
    out[0] = 1;
    out[1] = 3;
    put_u16(byte_order, &mut out[2..4], sequence);
    put_u32(byte_order, &mut out[4..8], reply_units);
    out[10] = 8;
    out[11] = u8::MAX;
    put_u16(byte_order, &mut out[12..14], present);
    out[14] = 0;
    if include_types {
        out[15] = count(types.len());
        out[16] = count(types.len());
    }
    out[17] = 8;
    put_u16(byte_order, &mut out[18..20], total_syms);
    if include_syms {
        out[20] = count(keys.len());
    }
    if present & 0x10 != 0 {
        out[21] = 8;
        out[24] = count(keys.len());
    }
    out[25] = if present & 0x20 != 0 { 8 } else { 0 };
    out[28] = if present & 0x08 != 0 { 8 } else { 0 };
    if include_modmap {
        out[31] = 8;
        out[32] = 248;
        out[33] = count(modifier_map.len());
    }
    out[34] = if present & 0x80 != 0 { 8 } else { 0 };
    out.extend_from_slice(&body);
    out
}
