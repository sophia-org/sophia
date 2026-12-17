// Replies to the cursor requests of RENDER and XFIXES.

fn encode_cursor_reply(byte_order: XByteOrder, reply: XClientReply) -> Result<Vec<u8>, XClientReply> {
    Ok(match reply {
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
