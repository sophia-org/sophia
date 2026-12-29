// Replies to the cursor requests of RENDER and XFIXES.

fn encode_cursor_reply(byte_order: XByteOrder, reply: XClientReply) -> Result<Vec<u8>, XClientReply> {
    Ok(match reply {
        XClientReply::XfixesGetCursorImage {
            sequence,
            x,
            y,
            serial,
            image,
        } => {
            let (width, height, hotspot_x, hotspot_y, pixels) = image.as_deref().map_or(
                (0, 0, 0, 0, &[][..]),
                |image| (image.width, image.height, image.hotspot_x, image.hotspot_y, &image.premultiplied_bgra[..]),
            );
            let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN + pixels.len()];
            write_reply_header(byte_order, &mut out, sequence, u32::try_from(pixels.len() / 4).unwrap_or(0));
            put_u16(byte_order, &mut out[8..10], x as u16);
            put_u16(byte_order, &mut out[10..12], y as u16);
            put_u16(byte_order, &mut out[12..14], width);
            put_u16(byte_order, &mut out[14..16], height);
            put_u16(byte_order, &mut out[16..18], hotspot_x);
            put_u16(byte_order, &mut out[18..20], hotspot_y);
            put_u32(byte_order, &mut out[20..24], serial);
            // Xorg answers with the premultiplied ARGB words it was given,
            // which is what the stored [b, g, r, a] bytes are as a word.
            for (word, pixel) in out[X_CLIENT_OUTPUT_RECORD_LEN..]
                .as_chunks_mut::<4>().0.iter_mut()
                .zip(pixels.as_chunks::<4>().0)
            {
                put_u32(byte_order, word, u32::from_le_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]));
            }
            out
        }
        XClientReply::XfixesGetCursorName { sequence, atom, name } => {
            let padded = name.len().div_ceil(4) * 4;
            let mut out = vec![0; X_CLIENT_OUTPUT_RECORD_LEN + padded];
            write_reply_header(byte_order, &mut out, sequence, u32::try_from(padded / 4).unwrap_or(0));
            put_u32(byte_order, &mut out[8..12], atom);
            put_u16(byte_order, &mut out[12..14], u16::try_from(name.len()).unwrap_or(u16::MAX));
            out[X_CLIENT_OUTPUT_RECORD_LEN..X_CLIENT_OUTPUT_RECORD_LEN + name.len()]
                .copy_from_slice(name.as_bytes());
            out
        }
        other => return Err(other),
    })
}
