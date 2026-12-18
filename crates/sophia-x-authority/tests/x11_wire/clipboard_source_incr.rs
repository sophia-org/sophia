//! ICCCM INCR from a cross-namespace X source into the authority's proxy
//! requestor, bounded by the 64 KiB portal payload.
use super::clipboard_source_replies::{Conversion, Harness};
use super::*;
use std::io::Write;

const CAP: usize = 65_536;

fn error_codes(seen: &[[u8; 32]]) -> Vec<u8> {
    seen.iter()
        .filter(|record| record[0] == 0)
        .map(|record| record[1])
        .collect()
}

/// Header, then the source's own Deleted notice for it.
fn start(harness: &mut Harness, lower_bound: u32) -> Conversion {
    let at = harness.convert();
    harness.subscribe(at);
    harness.incr_header(at, lower_bound);
    let seen = harness.sync();
    assert_eq!(
        harness.deletes(&seen, at),
        1,
        "the header delete asks for the first chunk"
    );
    at
}

fn chunk(harness: &mut Harness, at: Conversion, bytes: &[u8]) -> Vec<[u8; 32]> {
    harness.change(at, harness.utf8, 8, bytes);
    harness.sync()
}

#[test]
fn incr_text_coalesces_chunks_in_either_byte_order() {
    for order in [XByteOrder::LittleEndian, XByteOrder::BigEndian] {
        let mut harness = Harness::new(order);
        let at = start(&mut harness, 6);
        // The chunk boundary splits é; only the assembled text is UTF-8.
        for part in [&b"h\xc3"[..], b"\xa9llo"] {
            let seen = chunk(&mut harness, at, part);
            assert_eq!(harness.deletes(&seen, at), 1, "each chunk is deleted once");
            harness.no_payload();
        }
        chunk(&mut harness, at, b"");
        let payload = harness.payload();
        assert_eq!(payload.transfer, at.transfer);
        assert_eq!(payload.bytes.as_deref(), Ok("héllo".as_bytes()));
        let late = chunk(&mut harness, at, b"late");
        assert_eq!(
            error_codes(&late),
            [3],
            "a completed proxy refuses late writes"
        );
        harness.no_payload();
    }
}

#[test]
fn incr_accepts_exactly_the_cap_and_refuses_one_byte_more() {
    let mut harness = Harness::new(XByteOrder::LittleEndian);
    let half = vec![b'a'; CAP / 2];
    let at = start(&mut harness, CAP as u32);
    chunk(&mut harness, at, &half);
    chunk(&mut harness, at, &half);
    chunk(&mut harness, at, b"");
    assert_eq!(harness.payload().bytes.map(|bytes| bytes.len()), Ok(CAP));

    let at = start(&mut harness, 0);
    chunk(&mut harness, at, &half);
    chunk(&mut harness, at, &half);
    let seen = chunk(&mut harness, at, b"b");
    assert_eq!(
        harness.deletes(&seen, at),
        0,
        "the overflowing chunk is not acknowledged"
    );
    let payload = harness.payload();
    assert_eq!(payload.transfer, at.transfer);
    assert_eq!(
        payload.bytes,
        Err(ClipboardSelectionExecutionError::PayloadTooLarge)
    );

    // A declared size over the cap ends the conversion before any chunk.
    let at = harness.convert();
    harness.subscribe(at);
    harness.incr_header(at, CAP as u32 + 1);
    let seen = harness.sync();
    assert_eq!(
        harness.deletes(&seen, at),
        0,
        "the source is never asked for a chunk"
    );
    assert_eq!(
        harness.payload().bytes,
        Err(ClipboardSelectionExecutionError::PayloadTooLarge)
    );
}

#[test]
fn incr_refuses_malformed_headers_and_undersized_totals() {
    let mut harness = Harness::new(XByteOrder::BigEndian);
    let incr = harness.intern("INCR");
    for (format, bytes) in [
        (8, &b"abcd"[..]),
        (32, &[0, 0, 0, 4, 0, 0, 0, 4][..]),
        (32, &[][..]),
    ] {
        let at = harness.convert();
        harness.subscribe(at);
        harness.change(at, incr, format, bytes);
        harness.notify(at, at.property);
        let seen = harness.sync();
        assert_eq!(harness.deletes(&seen, at), 0);
        assert_eq!(
            harness.payload().bytes,
            Err(ClipboardSelectionExecutionError::Property)
        );
    }
    // The header promises at least ten bytes; five then the end is short.
    let at = start(&mut harness, 10);
    chunk(&mut harness, at, b"short");
    chunk(&mut harness, at, b"");
    assert_eq!(
        harness.payload().bytes,
        Err(ClipboardSelectionExecutionError::Property)
    );
}

#[test]
fn incr_coalesces_only_the_requested_text_target() {
    let mut harness = Harness::new(XByteOrder::LittleEndian);
    let at = start(&mut harness, 0);
    chunk(&mut harness, at, b"text");
    harness.change(at, X_ATOM_ATOM, 8, b"atom");
    harness.sync();
    let payload = harness.payload();
    assert_eq!(payload.transfer, at.transfer);
    assert_eq!(
        payload.bytes,
        Err(ClipboardSelectionExecutionError::UnsupportedTarget)
    );

    // TARGETS is answered whole; an INCR header for it is refused.
    let at = harness.convert_to("TARGETS");
    harness.subscribe(at);
    harness.incr_header(at, 4);
    let seen = harness.sync();
    assert_eq!(harness.deletes(&seen, at), 0);
    assert_eq!(
        harness.payload().bytes,
        Err(ClipboardSelectionExecutionError::UnsupportedTarget)
    );
}

#[test]
fn incr_ends_when_the_owner_changes_midstream() {
    let mut harness = Harness::new(XByteOrder::LittleEndian);
    let at = start(&mut harness, 0);
    chunk(&mut harness, at, b"first");
    let (owner_window, selection, order) = (harness.owner_window, harness.selection, harness.order);
    harness
        .owner
        .write_all(&set_selection_owner_request(
            order,
            owner_window,
            selection,
            50,
        ))
        .unwrap();
    let seen = chunk(&mut harness, at, b"second");
    assert_eq!(harness.deletes(&seen, at), 0);
    assert_eq!(
        harness.payload().bytes,
        Err(ClipboardSelectionExecutionError::StaleOwnerGeneration)
    );
}

#[test]
fn incr_refuses_other_clients_and_duplicate_notifies() {
    let mut harness = Harness::new(XByteOrder::LittleEndian);
    let at = start(&mut harness, 0);
    chunk(&mut harness, at, b"mine ");
    harness
        .intruder
        .write_all(&change_property_request(
            XByteOrder::LittleEndian,
            XPropertyMode::Replace,
            at.proxy,
            at.property,
            harness.utf8,
            8,
            b"theirs",
        ))
        .unwrap();
    let refused = read_x_record(&mut harness.intruder);
    assert_eq!(
        &refused[..2],
        &[0, 10],
        "another client cannot write the proxy"
    );
    harness.notify(at, at.property);
    assert_eq!(
        error_codes(&harness.sync()),
        [10],
        "a second notify is refused mid-transfer"
    );
    harness.no_payload();
    chunk(&mut harness, at, b"only");
    chunk(&mut harness, at, b"");
    assert_eq!(harness.payload().bytes.as_deref(), Ok(&b"mine only"[..]));
}

#[test]
fn incr_partial_data_never_reaches_the_collector_on_cancel_or_disconnect() {
    let mut harness = Harness::new(XByteOrder::LittleEndian);
    let at = start(&mut harness, 0);
    chunk(&mut harness, at, b"partial");
    harness
        .executor
        .fail(at.transfer, ClipboardSelectionExecutionError::Denied)
        .unwrap();
    let late = chunk(&mut harness, at, b"more");
    assert_eq!(
        error_codes(&late),
        [3],
        "a cancelled proxy refuses the next chunk"
    );
    harness.no_payload();

    let at = start(&mut harness, 0);
    chunk(&mut harness, at, b"partial");
    harness.owner.shutdown(std::net::Shutdown::Both).unwrap();
    harness.no_payload();
    harness
        .executor
        .fail(at.transfer, ClipboardSelectionExecutionError::Disconnected)
        .unwrap();
    harness.no_payload();
}

#[test]
fn a_single_oversized_source_write_fails_the_transfer_at_once() {
    let mut harness = Harness::new(XByteOrder::LittleEndian);
    let oversized = vec![b'x'; CAP + 1];
    // Another client's oversized write is refused for access, not size, and
    // leaves the source's transfer running.
    let at = start(&mut harness, 0);
    chunk(&mut harness, at, b"kept");
    harness
        .intruder
        .write_all(&change_property_request(
            XByteOrder::LittleEndian,
            XPropertyMode::Replace,
            at.proxy,
            at.property,
            harness.utf8,
            8,
            &oversized,
        ))
        .unwrap();
    assert_eq!(&read_x_record(&mut harness.intruder)[..2], &[0, 10]);
    harness.no_payload();
    // The source's own oversized write, mid-INCR and as a whole reply.
    let seen = chunk(&mut harness, at, &oversized);
    assert_eq!(
        error_codes(&seen),
        [11],
        "an oversized property write is BadAlloc"
    );
    let payload = harness.payload();
    assert_eq!(payload.transfer, at.transfer);
    assert_eq!(
        payload.bytes,
        Err(ClipboardSelectionExecutionError::PayloadTooLarge)
    );
    let at = harness.convert();
    harness.change(at, harness.utf8, 8, &oversized);
    assert_eq!(error_codes(&harness.sync()), [11]);
    let payload = harness.payload();
    assert_eq!(payload.transfer, at.transfer);
    assert_eq!(
        payload.bytes,
        Err(ClipboardSelectionExecutionError::PayloadTooLarge)
    );
}

#[test]
fn incr_final_empty_chunk_completes_exactly_once() {
    let mut harness = Harness::new(XByteOrder::LittleEndian);
    let at = start(&mut harness, 0);
    let seen = chunk(&mut harness, at, b"");
    assert_eq!(
        harness.deletes(&seen, at),
        0,
        "the end needs no further chunk"
    );
    let payload = harness.payload();
    assert_eq!(payload.transfer, at.transfer);
    assert_eq!(payload.bytes, Ok(Vec::new()));
    let late = chunk(&mut harness, at, b"");
    assert_eq!(error_codes(&late), [3], "a second end reaches no proxy");
    harness.no_payload();
}
