//! `TARGET_POINTER` of draft shell revision 20: every field of the pinned
//! layout, the target flags of every row of the pinned pointer table, and what
//! a client keeps. The C SDK runs the same cases in
//! `src/tests/shell_r20_pointer_test.c`.
#![cfg(feature = "experimental-shell-r20")]
use kdl::{KdlDocument, KdlNode, KdlValue};
use sophia_shell_protocol::shell_files::*;
use sophia_shell_protocol::shell_r20::Limits;
use sophia_shell_protocol::shell_r20::pointer::*;
use sophia_shell_protocol::*;

const H: usize = SHELL_FILE_HEADER_BYTES;
const GRANT: ContentGrant = ContentGrant {
    connection_epoch: 7,
    content_grant_epoch: 8,
};
const PLACE: Place = Place {
    output: ContentOutputId {
        id: 11,
        generation: 12,
    },
    candidate_generation: 13,
    presentation_epoch: 14,
    interaction_generation: 15,
    allocation: ContentAllocationId {
        id: 16,
        generation: 17,
    },
    target_id: 18,
    target_generation: 19,
    action_id: 20,
};
const OTHER: Place = Place {
    target_id: 28,
    ..PLACE
};

fn limits(hover: bool, press: bool, drag: bool) -> Limits {
    let mut base = ContentLimits::prototype(GRANT);
    base.max_pending_actions = 3;
    Limits {
        base,
        hover_granted: hover,
        press_granted: press,
        drag_granted: drag,
        drag_axis_steps: if drag { 256 } else { 0 },
        drag_max_rate_millihz: if drag { 60_000 } else { 0 },
        max_overlays: 0,
        max_overlay_extent_px: 0,
        max_overlay_bytes: 0,
        overlay_lifetime_ms: 0,
    }
}

fn event(event_id: u64, value: PointerValue) -> PointerEvent {
    PointerEvent {
        journal_sequence: 5,
        transaction: TransactionId::from_raw(3),
        grant: GRANT,
        event_id,
        value,
    }
}

/// The value that the tests give a field of the layout.
fn sample(body: &str, field: &str) -> i64 {
    match field {
        "transaction" => 3,
        "grant_connection_epoch" => 7,
        "grant_content_epoch" => 8,
        "output_id" => 11,
        "output_generation" => 12,
        "candidate_generation" => 13,
        "presentation_epoch" => 14,
        "interaction_generation" => 15,
        "allocation_id" => 16,
        "allocation_generation" => 17,
        "target_id" => 18,
        "target_generation" => 19,
        "action_id" => 20,
        "event_id" => 21,
        "sequence" => 22,
        "press_id" => 23,
        "state" => 1,
        "outcome" => 3,
        "reason" if body == "PointerPressEnd" => 6,
        "reason" | "reserved" | "reserved_tail" => 0,
        "x" => 256,
        "y" => 4096,
        "final" => 1,
        "steps_vertical" => -16,
        "steps_horizontal" => 3,
        "kind" => 2,
        _ => panic!("{body}.{field}"),
    }
}

fn number(node: &KdlNode, key: &str) -> Option<i64> {
    node.get(key)
        .and_then(KdlValue::as_integer)
        .map(|n| n.try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: i64, size: usize) {
    bytes[at..at + size].copy_from_slice(&value.to_le_bytes()[..size]);
}

/// Decodes, and encodes what it got.
fn again(kind: u16, bytes: &[u8]) -> Option<Vec<u8>> {
    if kind == 283 {
        PointerAck::decode(bytes).ok()?.encode().ok()
    } else {
        PointerEvent::decode(bytes).ok()?.encode().ok()
    }
}

#[test]
fn every_field_of_the_layout() {
    let layout: KdlDocument = include_str!("../../../spec/sophia-shell-r20.kdl")
        .parse()
        .unwrap();
    let named = |node: &KdlNode, name| node.get(0).and_then(KdlValue::as_string) == Some(name);
    let (mut bodies, mut fields) = (0, 0);
    for declared in layout.nodes() {
        if !matches!(declared.name().value(), "event" | "candidate") {
            continue;
        }
        let name = declared.get(0).and_then(KdlValue::as_string).unwrap();
        let kind = number(declared, "kind").unwrap();
        let body = layout
            .nodes()
            .iter()
            .find(|n| n.name().value() == "body" && named(n, name))
            .unwrap();
        let size = number(body, "size").unwrap() as usize;
        let rows = body.children().unwrap().nodes();
        let place = |row: &KdlNode| {
            let at = number(row, "offset").unwrap() as usize;
            let kind = row.get("type").and_then(KdlValue::as_string).unwrap();
            (H + at, kind[1..].parse::<usize>().unwrap() / 8)
        };
        let mut bytes = vec![0; H + size];
        let event = kind != 283;
        for (at, width, value) in [
            (0, 4, (H + size) as i64),
            (4, 2, 1),
            (6, 2, kind),
            (8, 8, 7),
            (16, 8, if event { 0 } else { 5 }),
            (24, 8, if event { 5 } else { 0 }),
        ] {
            put(&mut bytes, at, value, width);
        }
        let mut end = H;
        for row in rows {
            let (at, width) = place(row);
            assert_eq!(at, end, "{name}: the fields leave no gap");
            end += width;
            let field = row.get(0).and_then(KdlValue::as_string).unwrap();
            put(&mut bytes, at, sample(name, field), width);
        }
        assert_eq!(end, bytes.len(), "{name}");
        let kind = kind as u16;
        assert_eq!(again(kind, &bytes).as_ref(), Some(&bytes), "{name}");
        bodies += 1;
        for row in rows {
            let (at, width) = place(row);
            let mut wrong = vec![];
            if row.get("nonzero").is_some() || size == 128 && (H + 24..H + 104).contains(&at) {
                wrong.push(0);
            }
            if number(row, "value") == Some(0) {
                wrong.push(1);
            }
            wrong.extend(number(row, "min").map(|n| n - 1));
            wrong.extend(number(row, "max").map(|n| n + 1));
            assert!(!wrong.is_empty());
            for value in wrong {
                let mut changed = bytes.clone();
                put(&mut changed, at, value, width);
                assert_eq!(again(kind, &changed), None, "{name} at {at}: {value}");
            }
            fields += 1;
        }
        // Every other length and every wrong header.
        for length in (0..=bytes.len() + 4).filter(|n| *n != bytes.len()) {
            let mut changed = bytes.clone();
            changed.resize(length, 0);
            assert_eq!(again(kind, &changed), None);
            if length >= 4 {
                put(&mut changed, 0, length as i64, 4);
                assert_eq!(again(kind, &changed), None);
            }
        }
        for (at, width, value) in [
            (4, 2, 2),
            (6, 2, 37),
            (8, 8, 9),
            (16, 8, if event { 1 } else { 0 }),
            (24, 8, if event { 0 } else { 1 }),
        ] {
            let mut changed = bytes.clone();
            put(&mut changed, at, value, width);
            assert_eq!(again(kind, &changed), None, "{name} header {at}");
        }
    }
    assert_eq!((bodies, fields), (6, 78));
}

#[test]
fn values_arrive_unchanged() {
    for value in [
        PointerValue::Hover {
            over: Some(PLACE),
            reason: 0,
            sequence: 1,
        },
        PointerValue::Hover {
            over: None,
            reason: 8,
            sequence: 2,
        },
        PointerValue::Press {
            place: PLACE,
            press_id: 1,
        },
        PointerValue::PressEnd {
            press_id: 1,
            outcome: 1,
            reason: 0,
        },
        PointerValue::Drag {
            press_id: 1,
            x: 9,
            y: 10,
            last: false,
            sequence: 1,
        },
        PointerValue::Steps {
            place: PLACE,
            vertical: 0,
            horizontal: -1,
            sequence: 1,
        },
    ] {
        let sent = event(21, value);
        assert_eq!(PointerEvent::decode(&sent.encode().unwrap()), Ok(sent));
    }
    // What a single field cannot show.
    for value in [
        PointerValue::Hover {
            over: Some(PLACE),
            reason: 1,
            sequence: 1,
        },
        PointerValue::Hover {
            over: None,
            reason: 0,
            sequence: 1,
        },
        PointerValue::PressEnd {
            press_id: 1,
            outcome: 2,
            reason: 2,
        },
        PointerValue::PressEnd {
            press_id: 1,
            outcome: 3,
            reason: 0,
        },
        PointerValue::PressEnd {
            press_id: 1,
            outcome: 3,
            reason: 1,
        },
        PointerValue::Steps {
            place: PLACE,
            vertical: 0,
            horizontal: 0,
            sequence: 1,
        },
    ] {
        assert!(event(21, value).encode().is_err(), "{value:?}");
    }
    // Over none names no target.
    let none = PointerValue::Hover {
        over: None,
        reason: 1,
        sequence: 1,
    };
    let bytes = event(21, none).encode().unwrap();
    for at in (24..104).step_by(8) {
        let mut changed = bytes.clone();
        changed[H + at] = 1;
        assert!(PointerEvent::decode(&changed).is_err());
    }
}

/// Released has reason 0. Cancelled has 2 to 8: reason 1 is for hover only.
#[test]
fn press_end_reasons() {
    let mut bytes = event(21, end(1, 3, 6)).encode().unwrap();
    for outcome in 0..=4 {
        for reason in 0..=9 {
            let valid = match outcome {
                1 | 2 => reason == 0,
                3 => (2..=8).contains(&reason),
                _ => false,
            };
            let sent = event(21, end(1, outcome, reason));
            assert_eq!(sent.encode().is_ok(), valid, "{outcome} {reason}");
            put(&mut bytes, H + 40, outcome.into(), 2);
            put(&mut bytes, H + 42, reason.into(), 2);
            let decoded = PointerEvent::decode(&bytes).ok();
            assert_eq!(decoded, valid.then_some(sent), "{outcome} {reason}");
        }
    }
}

fn target() -> ContentTarget {
    ContentTarget {
        surface_index: 0,
        action_kind: 1,
        target_id: 18,
        target_generation: 19,
        action_id: 20,
        bounds_px: ContentPixelRect {
            x: 1,
            y: 2,
            width: 30,
            height: 20,
        },
    }
}

#[test]
fn every_flag_set_of_the_pointer_table() {
    let (mut sets, mut refused) = (0, 0);
    for line in include_str!("../../../spec/golden/sophia-shell-r20-pointer.tsv").lines() {
        let f: Vec<_> = line.split('\t').collect();
        // Rows on Limits, and the control without the bit, name no flags.
        if line.starts_with('#') || matches!(f[2], "none" | "limits") {
            continue;
        }
        let granted: Vec<_> = f[2].split(' ').map(|n| n == "1").collect();
        let limits = match granted[..] {
            [hover, press, drag] => limits(hover, press, drag),
            _ => limits(false, false, false),
        };
        let accept = f[5] != "commit malformed";
        for set in f[3].split(", ") {
            let words = set.split(" on ").next().unwrap();
            let flags = match words {
                "none" => 0,
                "bit 6" => 1 << 6,
                _ => words.split(' ').fold(0, |flags, word| {
                    flags
                        | match word {
                            "HOVER" => HOVER,
                            "PRESS" => PRESS,
                            "STEPS_VERTICAL" => STEPS_VERTICAL,
                            "STEPS_HORIZONTAL" => STEPS_HORIZONTAL,
                            "DRAG_X" => DRAG_X,
                            "DRAG_Y" => DRAG_Y,
                            _ => panic!("{line}"),
                        }
                }),
            };
            sets += 1;
            let row = encode_target(&limits, &target(), flags);
            assert_eq!(row.is_ok(), accept, "{line}");
            let mut bytes: [u8; TARGET_BYTES] = encode_target(&limits, &target(), 0)
                .unwrap()
                .try_into()
                .unwrap();
            bytes[44..].copy_from_slice(&flags.to_le_bytes());
            let decoded = decode_target(&limits, &bytes);
            if accept {
                assert_eq!(row.unwrap(), bytes);
                assert_eq!(decoded, Ok((target(), flags)));
            } else {
                refused += 1;
                assert!(decoded.is_err());
            }
        }
    }
    assert_eq!((sets, refused), (102, 11));
}

#[test]
fn target_rows_keep_the_old_rules() {
    let limits = limits(true, true, true);
    let row = encode_target(&limits, &target(), HOVER | PRESS | DRAG_X | DRAG_Y).unwrap();
    let row: [u8; TARGET_BYTES] = row.try_into().unwrap();
    // Surface, action kind, ids, then an empty, negative or overflowing box.
    for (at, width, value) in [
        (0, 2, 8),
        (2, 2, 2),
        (4, 8, 0),
        (12, 8, 0),
        (20, 8, 0),
        (28, 4, -1),
        (32, 4, -1),
        (36, 4, 0),
        (40, 4, 0),
        (36, 4, i64::from(i32::MAX)),
        (40, 4, i64::from(i32::MAX)),
    ] {
        let mut changed = row;
        put(&mut changed, at, value, width);
        assert!(decode_target(&limits, &changed).is_err(), "{at} = {value}");
    }
}

fn action(event_id: u64, kind: u16) -> ContentAction {
    let some = u64::from(kind != 2);
    ContentAction {
        grant: GRANT,
        output: PLACE.output,
        candidate_generation: 13,
        presentation_epoch: 14,
        interaction_generation: 15,
        allocation: PLACE.allocation,
        target_id: 18 * some,
        target_generation: 19 * some,
        action_id: 20 * some,
        event_id,
        kind,
        reason: 0,
    }
}

#[test]
fn a_secondary_action_needs_press() {
    let header = ShellFileHeader {
        kind: ShellFileKind::Action,
        connection_epoch: 7,
        submission_id: 0,
        sequence: 5,
    };
    let transaction = TransactionId::from_raw(3);
    let (denied, granted) = (limits(true, false, true), limits(false, true, false));
    for kind in 1..=3 {
        let sent = action(21, kind);
        let bytes = encode_action(header, &denied, transaction, &sent).unwrap();
        assert_eq!(decode_action(&denied, &bytes), Ok((transaction, sent)));
        assert!(decode_shell_file_transaction(&bytes, ShellFileKind::Action).is_ok());
    }
    let sent = action(21, 4);
    assert!(encode_action(header, &denied, transaction, &sent).is_err());
    let bytes = encode_action(header, &granted, transaction, &sent).unwrap();
    assert_eq!(bytes[H + 112..H + 114], [4, 0]);
    assert_eq!(decode_action(&granted, &bytes), Ok((transaction, sent)));
    assert!(decode_action(&denied, &bytes).is_err());
    // Revision 19 has no such kind, and it has the rules of kind 1.
    assert!(decode_shell_file_transaction(&bytes, ShellFileKind::Action).is_err());
    for (at, value) in [(80, 0), (112, 5), (114, 1), (116, 1)] {
        let mut changed = bytes.clone();
        changed[H + at] = value;
        assert!(decode_action(&granted, &changed).is_err(), "{at}");
    }
    assert!(decode_action(&granted, &bytes[..H + 113]).is_err());
}

fn over(place: Place, sequence: u64) -> PointerValue {
    PointerValue::Hover {
        over: Some(place),
        reason: 0,
        sequence,
    }
}

fn left(reason: u16, sequence: u64) -> PointerValue {
    PointerValue::Hover {
        over: None,
        reason,
        sequence,
    }
}

fn press(place: Place, press_id: u64) -> PointerValue {
    PointerValue::Press { place, press_id }
}

fn end(press_id: u64, outcome: u16, reason: u16) -> PointerValue {
    PointerValue::PressEnd {
        press_id,
        outcome,
        reason,
    }
}

fn drag(press_id: u64, x: u32, last: bool, sequence: u64) -> PointerValue {
    PointerValue::Drag {
        press_id,
        x,
        y: 0,
        last,
        sequence,
    }
}

fn steps(sequence: u64) -> PointerValue {
    PointerValue::Steps {
        place: PLACE,
        vertical: 1,
        horizontal: 0,
        sequence,
    }
}

fn acks(state: &mut PointerState) -> Vec<(u16, u64)> {
    std::iter::from_fn(|| state.ack(TransactionId::from_raw(4), 6))
        .map(|ack| {
            assert_eq!(PointerAck::decode(&ack.encode().unwrap()), Ok(ack));
            (ack.kind as u16, ack.sequence)
        })
        .collect()
}

#[test]
fn a_client_follows_the_records() {
    let mut s = PointerState::new(&limits(true, true, true));
    let mut id = 0;
    let mut tell = |s: &mut PointerState, value| {
        id += 1;
        s.event(&event(id, value)).unwrap();
        (
            s.hover().map(|p| p.target_id),
            s.press().map(|p| p.target_id),
        )
    };
    // press-flushes-hover, then admitted-click-survives-leave-and-reenter.
    assert_eq!(tell(&mut s, over(PLACE, 1)), (Some(18), None));
    assert_eq!(tell(&mut s, over(OTHER, 2)), (Some(28), None));
    assert_eq!(tell(&mut s, press(OTHER, 1)), (Some(28), Some(28)));
    assert_eq!(tell(&mut s, left(1, 3)), (None, Some(28)));
    assert_eq!(tell(&mut s, over(OTHER, 4)), (Some(28), Some(28)));
    assert_eq!(tell(&mut s, end(1, 1, 0)), (Some(28), None));
    let mut on_other = action(7, 1);
    assert!(s.action(&on_other).is_err()); // hover is on another target
    on_other.target_id = 28;
    s.action(&on_other).unwrap();
    // A cancel repeats the id, and says nothing about the pointer.
    on_other.kind = 3;
    s.action(&on_other).unwrap();
    assert_eq!(s.hover(), Some(OTHER));
    assert_eq!(acks(&mut s), [(1, 4)]);
    assert_eq!(acks(&mut s), []);
    // drag-one-axis, then steps. The kinds are acknowledged apart.
    let mut id = 7;
    let mut tell = |s: &mut PointerState, value| {
        id += 1;
        s.event(&event(id, value)).unwrap();
    };
    tell(&mut s, over(PLACE, 5));
    tell(&mut s, press(PLACE, 2));
    tell(&mut s, drag(2, 0, false, 1));
    tell(&mut s, drag(2, 256, true, 2));
    tell(&mut s, end(2, 1, 0));
    tell(&mut s, steps(1));
    assert_eq!(acks(&mut s), [(1, 5), (2, 2), (3, 1)]);
    // lock-while-pressed: afterwards nothing is hovered or pressed.
    tell(&mut s, press(PLACE, 5));
    tell(&mut s, left(8, 6));
    tell(&mut s, end(5, 3, 8));
    assert_eq!((s.hover(), s.press()), (None, None));
    // secondary-release and a dismissal take new ids.
    s.action(&action(17, 4)).unwrap();
    s.action(&action(18, 2)).unwrap();
    assert_eq!(acks(&mut s), [(1, 6)]);
}

#[test]
fn a_client_refuses_what_session_may_not_send() {
    let mut s = PointerState::new(&limits(true, true, true));
    for (id, value) in [
        (1, over(PLACE, 1)),
        (2, press(PLACE, 4)),
        (3, drag(4, 1, false, 1)),
    ] {
        s.event(&event(id, value)).unwrap();
    }
    let refuse = |s: &PointerState, record: PointerEvent| {
        let mut changed = s.clone();
        assert!(changed.event(&record).is_err(), "{record:?}");
        // Refusing changes nothing.
        assert_eq!(format!("{changed:?}"), format!("{s:?}"));
    };
    for value in [
        over(PLACE, 1),         // a sequence again
        over(PLACE, 3),         // one missing
        press(PLACE, 5),        // one is held
        end(5, 1, 0),           // another press
        end(4, 1, 0),           // no final value came
        drag(5, 1, false, 2),   // another press
        drag(4, 257, false, 2), // beyond the axis
        drag(4, 1, false, 3),
        steps(2),
    ] {
        refuse(&s, event(4, value));
    }
    refuse(&s, event(3, over(PLACE, 2)));
    let mut stale = event(4, over(PLACE, 2));
    stale.grant.content_grant_epoch = 9;
    refuse(&s, stale);
    s.event(&event(4, drag(4, 1, true, 2))).unwrap();
    refuse(&s, event(5, drag(4, 1, true, 3)));
    s.event(&event(5, end(4, 2, 0))).unwrap();
    refuse(&s, event(6, end(4, 2, 0)));
    refuse(&s, event(6, drag(4, 1, false, 3)));
    refuse(&s, event(6, press(PLACE, 4)));

    for wrong in [action(5, 1), action(6, 3)] {
        assert!(s.clone().action(&wrong).is_err());
    }
    let mut stale = action(6, 1);
    stale.grant.connection_epoch = 9;
    assert!(s.action(&stale).is_err());

    // Hover has to be current: on the record's target, or on none.
    let mut s = PointerState::new(&limits(true, true, true));
    s.event(&event(1, over(OTHER, 1))).unwrap();
    refuse(&s, event(2, press(PLACE, 1)));
    refuse(&s, event(2, steps(1)));
    assert!(s.action(&action(2, 1)).is_err());
    assert!(s.action(&action(2, 4)).is_err());
    s.action(&action(2, 2)).unwrap(); // a dismissal needs none
    // A repaint changes the rest of the place, not the target.
    let repainted = Place {
        candidate_generation: 90,
        presentation_epoch: 91,
        ..OTHER
    };
    s.event(&event(3, press(repainted, 1))).unwrap();
    // During a press, hover and steps are about its target only.
    refuse(&s, event(4, over(PLACE, 2)));
    s.event(&event(4, left(1, 2))).unwrap();
    refuse(&s, event(5, over(PLACE, 3)));
    refuse(&s, event(5, steps(1)));
    let mut on_other = steps(1);
    if let PointerValue::Steps { place, .. } = &mut on_other {
        *place = OTHER;
    }
    s.event(&event(5, on_other)).unwrap();

    // Each permission by itself.
    let (hover, press_only) = (limits(true, false, false), limits(false, true, false));
    refuse(&PointerState::new(&hover), event(1, press(PLACE, 1)));
    refuse(&PointerState::new(&hover), event(1, steps(1)));
    assert!(PointerState::new(&hover).action(&action(1, 4)).is_err());
    let mut s = PointerState::new(&press_only);
    refuse(&s, event(1, over(PLACE, 1)));
    s.event(&event(1, press(PLACE, 1))).unwrap();
    refuse(&s, event(2, drag(1, 0, true, 1)));
}

/// g-without-bit. The Limits object of a connection that did not select
/// `TARGET_POINTER` grants nothing, so its rows keep the reserved zero.
#[test]
fn a_row_has_no_flags_without_the_bit() {
    let header = ShellFileHeader {
        kind: ShellFileKind::Limits,
        connection_epoch: limits(false, false, false).base.grant.connection_epoch,
        submission_id: 0,
        sequence: 0,
    };
    let object = limits(false, false, false).encode(header, 0).unwrap();
    let limits = Limits::decode(&object, 0).unwrap();
    let flags = PRESS | DRAG_X | STEPS_VERTICAL;
    assert!(encode_target(&limits, &target(), flags).is_err());
    let mut row: [u8; TARGET_BYTES] = encode_target(&limits, &target(), 0)
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(decode_target(&limits, &row), Ok((target(), 0)));
    row[44..].copy_from_slice(&flags.to_le_bytes());
    assert!(decode_target(&limits, &row).is_err());
}

/// One row may take the wheel and a drag. Both need PRESS and its permission,
/// and the drag needs its own.
#[test]
fn wheel_and_drag_flags_need_both_permissions() {
    for step in [
        STEPS_VERTICAL,
        STEPS_HORIZONTAL,
        STEPS_VERTICAL | STEPS_HORIZONTAL,
    ] {
        for slide in [DRAG_X, DRAG_Y, DRAG_X | DRAG_Y] {
            for (press, drag) in [(false, false), (true, false), (false, true), (true, true)] {
                let limits = limits(false, press, drag);
                let row = |flags| encode_target(&limits, &target(), flags).is_ok();
                assert_eq!(row(step | slide | PRESS), press && drag);
                assert!(!row(step | slide));
            }
        }
    }
}

/// A press that drags has no steps. A step sent before it is still owed.
#[test]
fn a_drag_leaves_an_earlier_step_owed_and_takes_no_new_one() {
    let mut s = PointerState::new(&limits(false, true, true));
    let tell = |s: &mut PointerState, id, value| s.event(&event(id, value));
    tell(&mut s, 1, steps(1)).unwrap();
    tell(&mut s, 2, press(PLACE, 1)).unwrap();
    tell(&mut s, 3, drag(1, 8, false, 1)).unwrap();
    assert!(tell(&mut s, 4, steps(2)).is_err());
    assert_eq!(acks(&mut s), [(2, 1), (3, 1)]); // the ack crosses the drag
    tell(&mut s, 4, drag(1, 9, true, 2)).unwrap();
    assert!(tell(&mut s, 5, steps(2)).is_err());
    tell(&mut s, 5, end(1, 1, 0)).unwrap();
    tell(&mut s, 6, steps(2)).unwrap();
    assert_eq!(acks(&mut s), [(2, 2), (3, 2)]);
    // A press with steps is not a drag, and the next one may be.
    tell(&mut s, 7, press(PLACE, 2)).unwrap();
    tell(&mut s, 8, steps(3)).unwrap();
    tell(&mut s, 9, steps(4)).unwrap();
    assert!(tell(&mut s, 10, drag(2, 8, false, 3)).is_err());
    tell(&mut s, 10, end(2, 1, 0)).unwrap();
    tell(&mut s, 11, press(PLACE, 3)).unwrap();
    tell(&mut s, 12, drag(3, 8, true, 3)).unwrap();
    tell(&mut s, 13, end(3, 1, 0)).unwrap();
}

/// A cancel has the event_id and identity of its action. It takes no new id,
/// gets no ack and leaves the order of ids alone.
#[test]
fn a_cancel_names_its_action() {
    let mut s = PointerState::new(&limits(true, true, false));
    for (id, kind) in [(1, 1), (2, 2), (3, 4)] {
        assert_eq!(s.action(&action(id, kind)), Ok(true));
    }
    let before = format!("{s:?}");
    // Three are held, which is every place.
    assert!(s.action(&action(4, 1)).is_err());
    let changes: [fn(&mut ContentAction); 12] = [
        |a| a.output.id ^= 64,
        |a| a.output.generation ^= 64,
        |a| a.candidate_generation ^= 64,
        |a| a.presentation_epoch ^= 64,
        |a| a.interaction_generation ^= 64,
        |a| a.allocation.id ^= 64,
        |a| a.allocation.generation ^= 64,
        |a| a.target_id ^= 64,
        |a| a.target_generation ^= 64,
        |a| a.action_id ^= 64,
        |a| a.grant.connection_epoch ^= 64,
        |a| a.grant.content_grant_epoch ^= 64,
    ];
    for change in changes {
        let mut cancel = action(1, 3);
        change(&mut cancel);
        assert!(s.action(&cancel).is_err(), "{cancel:?}");
    }
    // Never issued, no id, and the dismissal has no target.
    for id in [4, 0, 2] {
        assert!(s.action(&action(id, 3)).is_err(), "{id}");
    }
    assert_eq!(format!("{s:?}"), before);
    // Its reason is its own.
    let mut cancel = action(1, 3);
    cancel.reason = 8;
    assert_eq!(s.action(&cancel), Ok(true));
    assert_eq!(s.answer(1), None);
    assert_eq!(acks(&mut s), []);
    let mut cancel = action(2, 2);
    cancel.kind = 3;
    assert_eq!(s.action(&cancel), Ok(true));
    // An answer that crosses with the cancel, and a second answer.
    assert_eq!(s.answer(3), Some(action(3, 4)));
    assert_eq!(s.answer(3), None);
    assert_eq!(s.action(&action(3, 3)), Ok(false));
    // The order goes on from the last id that was issued.
    assert!(s.action(&action(3, 1)).is_err());
    s.event(&event(4, over(PLACE, 1))).unwrap();
    assert_eq!(s.action(&action(5, 1)), Ok(true));
    assert!(s.action(&action(6, 5)).is_err());
}
