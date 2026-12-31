use super::*;
use sophia_engine::{ContentHoverChange, MAX_CONTENT_SUPPRESSED_BUTTONS_PER_SEAT};

const LIMIT: u32 = MAX_CONTENT_SUPPRESSED_BUTTONS_PER_SEAT as u32;
const A: DeviceId = DeviceId::from_raw(2);
const B: DeviceId = DeviceId::from_raw(3);

fn scene() -> PresentedContentBinding {
    let mut b = popout(Policy {
        hover: true,
        ..policy()
    });
    b.targets[2].pointer.hover = true;
    b
}

fn overflow(s: &mut ContentCaptureState, b: &PresentedContentBinding) -> ContentPointerInput {
    for code in 0..LIMIT {
        send_from(s, B, b, 140., button(code, true));
    }
    send_from(s, B, b, 140., button(LIMIT, true))
}

#[test]
fn quarantined_placement_cannot_restore_a_departed_pointer() {
    let b = scene();
    let mut s = ContentCaptureState::default();
    overflow(&mut s, &b);
    send_from(&mut s, A, &b, 140., Motion);
    assert!(
        s.departing_pointer_input(seat(), A)
            .unwrap()
            .hover
            .clear
            .is_some()
    );
    s.remove_device(A);
    // Session places the cursor before it decides who takes the event.
    s.observe_pointer_motion(seat(), B);
    let blocked = send_from(&mut s, B, &b, 180., Motion);
    assert_eq!(blocked.disposition, Disposition::Consumed);
    assert_eq!(blocked.hover.over, None);
    assert_eq!(refresh(&mut s, &b, 180.).hover.over, None);
    assert!(s.quarantines_motion(B));
    send_from(&mut s, B, &b, 180., button(LIMIT, false));
    assert!(!s.quarantines_motion(B));
    assert_eq!(refresh(&mut s, &b, 180.).hover.over, None);
    assert_eq!(send_from(&mut s, B, &b, 180., wheel(120, 0)).event, None);
    assert_eq!(
        send_from(&mut s, B, &b, 180., Motion).hover.over.as_ref(),
        Some(&b.targets[2])
    );
}

#[test]
fn quarantined_placement_ends_an_older_over_and_count_once() {
    let b = scene();
    let mut s = ContentCaptureState::default();
    overflow(&mut s, &b);
    send_from(&mut s, A, &b, 140., Motion);
    send_from(&mut s, A, &b, 140., wheel(180, 0));
    assert_eq!(s.content_hover(seat()), Some(&b.targets[1]));
    for packet in [
        None,
        Some(Motion),
        Some(wheel(120, 0)),
        Some(primary(true)),
        Some(button(LIMIT, false)),
    ] {
        let mut trial = s.clone();
        trial.observe_pointer_motion(seat(), B);
        // A cover may take the packet. The next idle turn then owes the clear.
        let change = match packet {
            None => refresh(&mut trial, &b, 180.),
            Some(kind) => send_from(&mut trial, B, &b, 180., kind),
        };
        assert_eq!(
            change.hover.clear,
            Some((b.grant, Cause::Interrupted)),
            "{packet:?}"
        );
        assert_eq!(change.hover.over, None);
        assert!(change.discard_steps);
        assert_eq!(change.event, None);
        assert_eq!(trial.content_hover(seat()), None);
        let still = refresh(&mut trial, &b, 180.);
        assert_eq!(still.hover, ContentHoverChange::default());
        assert!(!still.discard_steps);
        assert_eq!(
            send_from(&mut trial, A, &b, 140., Motion)
                .hover
                .over
                .as_ref(),
            Some(&b.targets[1])
        );
        assert_eq!(send_from(&mut trial, A, &b, 140., wheel(60, 0)).event, None);
    }
}

#[test]
fn a_clean_release_survives_quarantine_on_another_device() {
    let b = scene();
    let mut s = ContentCaptureState::default();
    send_from(&mut s, A, &b, 140., primary(true));
    assert_eq!(overflow(&mut s, &b).event, None);
    assert!(s.quarantines_motion(B));
    assert!(!s.quarantines_motion(A));
    s.observe_pointer_motion(seat(), B);
    let blocked = send_from(&mut s, B, &b, 180., Motion);
    assert_eq!(blocked.event, None);
    assert_eq!(send_from(&mut s, B, &b, 140., primary(false)).event, None);
    assert_eq!(refresh(&mut s, &b, 180.).hover.over, None);
    assert_eq!(s.captured_content_target(seat()), Some(&b.targets[1]));
    let release = send_from(&mut s, A, &b, 140., primary(false));
    assert_eq!(release.hover.over.as_ref(), Some(&b.targets[1]));
    assert_eq!(
        release.disposition,
        Disposition::Activated(b.targets[1].clone())
    );
    assert!(matches!(
        release.event,
        Some(Event::End {
            outcome: Outcome::Inside,
            ..
        })
    ));
    assert_eq!(s.captured_content_target(seat()), None);
}

#[test]
fn overflow_on_the_drag_device_cancels_once_with_the_last_trusted_value() {
    let b = popout(Policy {
        hover: true,
        ..drag()
    });
    let mut s = ContentCaptureState::default();
    send_from(&mut s, B, &b, 140., primary(true));
    let end = overflow(&mut s, &b);
    assert_eq!(end.hover.clear, Some((b.grant, Cause::Interrupted)));
    assert_eq!(
        end.event,
        Some(Event::End {
            target: b.targets[1].clone(),
            outcome: Outcome::Cancelled(Cause::Interrupted),
            drag: Some(Value { x: 64, y: 0 }),
        })
    );
    assert_eq!(s.captured_content_target(seat()), None);
    assert_eq!(send_from(&mut s, B, &b, 180., Motion).event, None);
    let release = send_from(&mut s, B, &b, 140., primary(false));
    assert_eq!(release.disposition, Disposition::Consumed);
    assert_eq!(release.event, None);
    assert_eq!(refresh(&mut s, &b, 140.).hover.over, None);
}

#[test]
fn global_overflow_counts_the_cancelled_press_only_once() {
    let b = scene();
    let mut s = ContentCaptureState::default();
    send_from(&mut s, A, &b, 140., primary(true));
    overflow(&mut s, &b);
    let devices = 10..10 + sophia_engine::MAX_CONTENT_CAPTURE_SEATS as u64;
    let mut ends = 0;
    for id in devices.clone() {
        let result = send_from(&mut s, DeviceId::from_raw(id), &b, 140., button(80, true));
        if let Some(Event::End {
            outcome: Outcome::Cancelled(Cause::Interrupted),
            ..
        }) = result.event
        {
            ends += 1;
        }
    }
    assert_eq!(ends, 1);
    assert!(s.quarantines_motion(A));
    assert!(s.owes_content_release(seat(), A, 0x110));
    assert!(!s.owes_content_release(seat(), A, 0x111));
    s.observe_pointer_motion(seat(), A);
    assert_eq!(refresh(&mut s, &b, 140.).hover.over, None);
    for id in devices {
        send_from(&mut s, DeviceId::from_raw(id), &b, 140., button(80, false));
    }
    for code in 0..=LIMIT {
        send_from(&mut s, B, &b, 140., button(code, false));
    }
    assert!(s.quarantines_motion(A));
    let last = send_from(&mut s, A, &b, 140., primary(false));
    assert_eq!(last.event, None);
    assert!(!s.quarantines_motion(A));
    assert!(!s.quarantines_motion(B));
    assert!(!s.owes_content_release(seat(), A, 0x110));
    assert_eq!(refresh(&mut s, &b, 140.).hover.over, None);
    assert!(send_from(&mut s, A, &b, 140., Motion).hover.over.is_some());
}

#[test]
fn a_cover_settles_only_the_original_button_on_its_seat_and_device() {
    let b = scene();
    let mut s = ContentCaptureState::default();
    let other_seat = SeatId::from_raw(2);
    send_from(&mut s, A, &b, 140., primary(true));
    for held in [true, false] {
        if !held {
            let end = s.cancel_content_pointer(seat());
            assert!(matches!(end.event, Some(Event::End { .. })));
        }
        assert!(s.owes_content_release(seat(), A, 0x110));
        assert!(!s.owes_content_release(seat(), B, 0x110));
        assert!(!s.owes_content_release(other_seat, A, 0x110));
        assert!(!s.owes_content_release(seat(), A, 0x111));
    }
    s.consume_covered_pointer(other_seat, A, primary(false));
    s.consume_covered_pointer(seat(), B, primary(false));
    s.consume_covered_pointer(seat(), A, button(0x111, false));
    assert!(s.owes_content_release(seat(), A, 0x110));
    s.consume_covered_pointer(seat(), A, primary(false));
    assert!(!s.owes_content_release(seat(), A, 0x110));
    assert_eq!(s.captured_content_target(seat()), None);
    assert_eq!(s.content_hover(seat()), None);
}

#[test]
fn a_press_under_cover_cannot_release_into_an_uncovered_application() {
    let mut s = ContentCaptureState::default();
    for kind in [Motion, wheel(60, 0), primary(true), primary(true)] {
        s.consume_covered_pointer(seat(), A, kind);
    }
    assert!(s.owes_content_release(seat(), A, 0x110));
    assert_eq!(s.captured_content_target(seat()), None);
    assert_eq!(s.content_hover(seat()), None);
    let release = resolve_content_pointer_input(
        &mut s,
        seat(),
        A,
        primary(false),
        point(140.),
        &[],
        None,
        true,
    );
    assert_eq!(release.disposition, Disposition::Consumed);
    assert_eq!(release.event, None);
    assert_eq!(release.hover, ContentHoverChange::default());
    assert!(!s.owes_content_release(seat(), A, 0x110));
    let b = scene();
    assert_eq!(send_from(&mut s, A, &b, 140., wheel(60, 0)).event, None);
    assert_eq!(
        send_from(&mut s, A, &b, 140., primary(true)).disposition,
        Disposition::Captured
    );
}

#[test]
fn covered_packets_repay_both_suppressed_and_quarantined_buttons() {
    let mut s = ContentCaptureState::default();
    for code in 0..=LIMIT {
        s.consume_covered_pointer(seat(), B, button(code, true));
    }
    assert!(s.quarantines_motion(B));
    assert!(s.owes_content_release(seat(), B, LIMIT));
    assert!(!s.owes_content_release(seat(), A, LIMIT));
    assert!(!s.owes_content_release(seat(), B, LIMIT + 1));
    assert!(!s.owes_content_release(seat(), B, u32::MAX));
    s.consume_covered_pointer(seat(), B, button(0, false));
    assert!(!s.owes_content_release(seat(), B, 0));
    s.consume_covered_pointer(seat(), B, button(LIMIT, false));
    assert!(!s.quarantines_motion(B));
    assert!(!s.owes_content_release(seat(), B, LIMIT));
    assert!(s.owes_content_release(seat(), B, 1));
    s.remove_device(B);
    assert!(!s.owes_content_release(seat(), B, 1));
}

#[test]
fn a_covered_release_cannot_end_an_untrackable_quarantine() {
    let mut s = ContentCaptureState::default();
    for code in 0..LIMIT {
        s.consume_covered_pointer(seat(), B, button(code, true));
    }
    s.consume_covered_pointer(seat(), B, button(u32::MAX, true));
    assert!(s.owes_content_release(seat(), B, u32::MAX));
    s.consume_covered_pointer(seat(), B, button(u32::MAX, false));
    assert!(s.quarantines_motion(B));
    s.remove_device(B);
    assert!(!s.quarantines_motion(B));
    assert!(!s.owes_content_release(seat(), B, u32::MAX));
}
