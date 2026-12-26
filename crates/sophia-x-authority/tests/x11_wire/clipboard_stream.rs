//! The opted-in 1 MiB clipboard trial (t359) between two X clients through
//! the frontend's files coordinator. Nothing here lowers the INCR threshold:
//! a large paste reaches it at the production request bound.
use super::{clipboard_delivery::*, *};
use std::{
    io::Write,
    time::{Duration, Instant},
};

const STREAM: usize = MAX_CLIPBOARD_STREAM_BYTES;
/// Source INCR chunks, each one request below the advertised bound.
const SOURCE_CHUNK: usize = 128 * 1024;

fn streamed(selection: &str, order: XByteOrder) -> Delivery {
    Delivery::configured(selection, XByteOrder::LittleEndian, order, |config| {
        config.with_clipboard_streaming_trial(true)
    })
}

/// Reads and deletes a converted value, following INCR when its size needs it.
fn receive(d: &mut Delivery, property: u32, len: usize) -> Vec<u8> {
    if len <= X_CLIPBOARD_INCR_THRESHOLD_BYTES {
        let (kind, format, bytes) = d.recipient.get(property, true);
        assert_eq!(
            (kind, format),
            (d.utf8, 8),
            "a small value stays one property"
        );
        return bytes;
    }
    assert_eq!(
        d.header(property) as usize,
        len,
        "the header states the exact size"
    );
    let mut bytes = Vec::with_capacity(len);
    loop {
        let chunk = d.chunk(property, false);
        if chunk.is_empty() {
            return bytes;
        }
        bytes.extend_from_slice(&chunk);
    }
}

fn set_previous(d: &mut Delivery, property: u32) {
    let request = change_property_request(
        d.recipient.order,
        XPropertyMode::Replace,
        d.recipient.window,
        property,
        d.utf8,
        8,
        b"previous",
    );
    d.recipient.stream.write_all(&request).unwrap();
}

fn assert_previous(d: &mut Delivery, property: u32) {
    let kept = d.recipient.get(property, false);
    assert_eq!(
        kept,
        (d.utf8, 8, b"previous".to_vec()),
        "a failure leaves the old value"
    );
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "counts threads through /proc/self/task"
)]
fn streamed_text_crosses_both_limits_for_both_selections_and_orders() {
    for (selection, order) in [
        ("CLIPBOARD", XByteOrder::LittleEndian),
        ("CLIPBOARD", XByteOrder::BigEndian),
        ("PRIMARY", XByteOrder::LittleEndian),
        ("PRIMARY", XByteOrder::BigEndian),
    ] {
        let mut d = streamed(selection, order);
        // One property past v1; the largest stored property, appended within
        // the request bound and delivered by INCR; 1 MiB as source INCR with
        // an understated lower bound.
        for (len, source_chunk) in [
            (65_537, None),
            (X_PROPERTY_MAX_VALUE_BYTES, None),
            (STREAM, Some(SOURCE_CHUNK)),
        ] {
            let payload = text(len);
            let property = d.recipient.atom("STREAMED");
            let window = d.recipient.window;
            assert_eq!(
                d.serve(window, "UTF8_STRING", property, &payload, source_chunk),
                property,
                "{selection} {order:?} {len} {source_chunk:?}"
            );
            assert!(
                receive(&mut d, property, len) == payload,
                "{selection} {order:?} {len}"
            );
        }
    }
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "counts threads through /proc/self/task"
)]
fn each_transfer_stops_exactly_at_its_own_limit() {
    for (streaming, limit) in [(true, STREAM), (false, MAX_CLIPBOARD_TEXT_HANDOFF_BYTES)] {
        let mut d = Delivery::configured(
            "CLIPBOARD",
            XByteOrder::LittleEndian,
            XByteOrder::LittleEndian,
            |config| config.with_clipboard_streaming_trial(streaming),
        );
        let window = d.recipient.window;
        let property = d.recipient.atom("KEPT");
        set_previous(&mut d, property);
        d.incr_limit = Some(limit);
        // The INCR lower bound equals the limit, so only the cumulative count
        // refuses the last byte. A whole reply also stops at one stored
        // property and fails rather than truncating.
        for source_chunk in [Some(SOURCE_CHUNK), None] {
            let whole = limit.min(X_PROPERTY_MAX_VALUE_BYTES);
            let over = text(if source_chunk.is_some() { limit } else { whole } + 1);
            assert_eq!(
                d.serve(window, "UTF8_STRING", property, &over, source_chunk),
                0,
                "{limit} + 1 is refused ({source_chunk:?})"
            );
            assert_previous(&mut d, property);
        }
        d.incr_limit = None;
        let exact = text(limit);
        assert_eq!(
            d.serve(window, "UTF8_STRING", property, &exact, Some(SOURCE_CHUNK)),
            property
        );
        assert!(
            receive(&mut d, property, limit) == exact,
            "{limit} is accepted"
        );
    }
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "counts threads through /proc/self/task"
)]
fn retained_deliveries_are_bounded_and_released() {
    let mut d = streamed("CLIPBOARD", XByteOrder::LittleEndian);
    let window = d.recipient.window;
    let started = Instant::now();
    let held: Vec<u32> = (0..4)
        .map(|slot| {
            let property = d.recipient.atom(&format!("HELD_{slot}"));
            let payload = text(STREAM);
            assert_eq!(
                d.serve(
                    window,
                    "UTF8_STRING",
                    property,
                    &payload,
                    Some(SOURCE_CHUNK)
                ),
                property
            );
            property
        })
        .collect();
    // Four unread 1 MiB copies fill the 4 MiB budget; any further INCR
    // install is refused before a header and leaves the old value.
    let property = d.recipient.atom("OVER_BUDGET");
    set_previous(&mut d, property);
    let more = text(X_CLIPBOARD_INCR_THRESHOLD_BYTES + 1);
    assert_eq!(d.serve(window, "UTF8_STRING", property, &more, None), 0);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the held grants must still be live to prove the budget"
    );
    assert_previous(&mut d, property);

    // The grant deadline ends each delivery between chunks; the sweep
    // releases the copies and stops itself.
    std::thread::sleep(Duration::from_millis(2_300));
    sweepers(0);
    assert_eq!(d.header(held[0]) as usize, STREAM);
    d.no_chunk(held[0]);
    assert_eq!(
        d.serve(window, "UTF8_STRING", property, &more, None),
        property
    );
    assert!(
        receive(&mut d, property, more.len()) == more,
        "the budget was released"
    );

    // A source that stalls mid-INCR fails at the deadline with no partial
    // value, and the next conversion is unaffected.
    let stalled = d.recipient.atom("STALLED");
    set_previous(&mut d, stalled);
    d.incr_limit = Some(STREAM / 2);
    assert_eq!(
        d.serve(
            window,
            "UTF8_STRING",
            stalled,
            &text(STREAM),
            Some(SOURCE_CHUNK)
        ),
        0
    );
    assert_previous(&mut d, stalled);
    d.incr_limit = None;
    let after = text(65_537);
    assert_eq!(
        d.serve(window, "UTF8_STRING", stalled, &after, None),
        stalled
    );
    assert!(receive(&mut d, stalled, after.len()) == after);
}

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "counts threads through /proc/self/task"
)]
fn a_one_mib_second_choice_survives_both_incr_ends_once() {
    use XByteOrder::{BigEndian, LittleEndian};
    for selection in ["CLIPBOARD", "PRIMARY"] {
        for (source, target) in [(LittleEndian, BigEndian), (BigEndian, LittleEndian)] {
            let d = Delivery::configured(selection, source, target, |config| {
                config.with_clipboard_streaming_trial(true)
            });
            binary_round_trip(d, STREAM);
        }
    }
}
