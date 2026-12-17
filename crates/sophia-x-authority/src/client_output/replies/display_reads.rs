// Replies to the read-only display requests of t354.

fn encode_display_read_reply(byte_order: XByteOrder, reply: XClientReply) -> Result<Vec<u8>, XClientReply> {
    Ok(match reply {
        XClientReply::RandrGetScreenInfo {
            sequence,
            timestamp,
            width,
            height,
            width_mm,
            height_mm,
            rate,
        } => {
            // shortcut: the rate list is sent to every client, where Xorg
            // sends it only after a 1.1+ QueryVersion. libXrandr always
            // negotiates 1.1+ first and both it and xcb size the list from
            // nInfo; record the client's version if a 1.0 client appears.
            // Header, one SCREENSIZE, then nRates and the one rate.
            let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN + 8 + 4];
            write_reply_header(byte_order, &mut out, sequence, 3);
            out[1] = 1; // supported rotations: Rotate_0 only
            put_u32(byte_order, &mut out[8..12], crate::X_SETUP_DEFAULT_ROOT);
            put_u32(byte_order, &mut out[12..16], timestamp);
            put_u32(byte_order, &mut out[16..20], timestamp);
            put_u16(byte_order, &mut out[20..22], 1); // nSizes
            put_u16(byte_order, &mut out[22..24], 0); // sizeID
            put_u16(byte_order, &mut out[24..26], 1); // rotation: Rotate_0
            put_u16(byte_order, &mut out[26..28], rate);
            put_u16(byte_order, &mut out[28..30], 2); // nInfo: nRates + rates
            for (at, value) in [(32, width), (34, height), (36, width_mm), (38, height_mm), (40, 1), (42, rate)] {
                put_u16(byte_order, &mut out[at..at + 2], value);
            }
            out
        }
        XClientReply::XkbGetKbdByName {
            sequence,
            min_keycode,
            max_keycode,
            found,
            reported,
            blocks,
        } => {
            let body: Vec<u8> = blocks
                .into_iter()
                .flat_map(|block| encode_x_client_reply(byte_order, block))
                .collect();
            let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN];
            write_reply_header(byte_order, &mut out, sequence, u32::try_from(body.len() / 4).unwrap_or(u32::MAX));
            out[1] = 3; // the core keyboard, as every nested block says
            out[8] = min_keycode;
            out[9] = max_keycode;
            // loaded and newKeyboard stay False: nothing is ever loaded.
            put_u16(byte_order, &mut out[12..14], found);
            put_u16(byte_order, &mut out[14..16], reported);
            out.extend_from_slice(&body);
            out
        }
        XClientReply::XF86VidModeGetGamma { sequence } => {
            let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN];
            write_reply_header(byte_order, &mut out, sequence, 0);
            // Gamma is sent as value * 10000, so 1.0 per channel.
            for at in [8, 12, 16] {
                put_u32(byte_order, &mut out[at..at + 4], 10_000);
            }
            out
        }
        other => return Err(other),
    })
}
