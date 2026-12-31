use super::*;
use sophia_engine::{
    ContentHoverChange, OpenedPopouts, content_hover_continues, content_target_continues,
};

fn hover() -> Policy {
    Policy {
        hover: true,
        ..policy()
    }
}

fn enter(s: &mut ContentCaptureState, b: &PresentedContentBinding) {
    let first = refresh(s, b, 140.0);
    assert_eq!(first.hover.clear, None);
    assert_eq!(first.hover.over.as_ref(), Some(&b.targets[1]));
    assert_eq!(s.content_hover(seat()), Some(&b.targets[1]));
}

#[test]
fn still_pointer_follows_a_presented_popout_and_silent_repaint() {
    let b = popout(hover());
    let mut s = ContentCaptureState::default();
    assert_eq!(
        s.refresh_content_pointer(seat(), point(140.0), &[], None)
            .hover,
        ContentHoverChange::default()
    );
    enter(&mut s, &b);
    let mut next = b.clone();
    next.presentation_epoch += 1;
    next.candidate_generation += 1;
    for t in &mut next.targets {
        t.presentation_epoch += 1;
        t.candidate_generation += 1;
    }
    reconcile_content_continuity(Some(&b), &mut next);
    assert_eq!(
        refresh(&mut s, &next, 140.0).hover,
        ContentHoverChange::default()
    );
    assert_eq!(s.content_hover(seat()), Some(&next.targets[1]));
    let removed = s.refresh_content_pointer(seat(), point(140.0), &[], None);
    assert_eq!(removed.hover.clear, Some((b.grant, Cause::Replaced)));
    assert_eq!(removed.hover.over, None);
    assert_eq!(s.cancel_content_pointer(seat()).hover.clear, None);
}

#[test]
fn motion_over_empty_space_still_owns_hover_when_the_target_appears() {
    let b = popout(hover());
    let mut s = ContentCaptureState::default();
    let a = DeviceId::from_raw(2);
    let other = DeviceId::from_raw(3);
    let motion =
        resolve_content_pointer_input(&mut s, seat(), a, Motion, point(140.0), &[], None, false);
    assert_eq!(motion.disposition, Disposition::Pass);
    assert_eq!(motion.hover, ContentHoverChange::default());

    let mut gone_first = s.clone();
    assert!(gone_first.departing_pointer_input(seat(), a).is_none());
    gone_first.remove_device(a);
    assert_eq!(
        refresh(&mut gone_first, &b, 140.0).hover,
        ContentHoverChange::default()
    );

    enter(&mut s, &b);
    assert!(s.departing_pointer_input(seat(), other).is_none());
    let gone = s.departing_pointer_input(seat(), a).unwrap();
    assert_eq!(gone.hover.clear, Some((b.grant, Cause::Interrupted)));
    s.remove_device(a);
    assert_eq!(
        refresh(&mut s, &b, 140.0).hover,
        ContentHoverChange::default()
    );
    assert_eq!(s.content_hover(seat()), None);
    let back = send_from(&mut s, other, &b, 140.0, Motion);
    assert_eq!(back.hover.over.as_ref(), Some(&b.targets[1]));
}

#[test]
fn removal_under_a_cover_needs_a_new_position_before_hover_returns() {
    let b = popout(hover());
    let mut s = ContentCaptureState::default();
    let a = DeviceId::from_raw(2);
    let other = DeviceId::from_raw(3);
    send_from(&mut s, a, &b, 140.0, Motion);
    assert!(s.cancel_content_pointer(seat()).hover.clear.is_some());
    // Lock and question routes remove devices without delivering feedback.
    s.remove_device(a);
    assert_eq!(refresh(&mut s, &b, 140.0).hover.over, None);
    s.observe_pointer_motion(SeatId::from_raw(9), other);
    assert_eq!(refresh(&mut s, &b, 140.0).hover.over, None);
    // The question places the pointer itself. Its motion stays silent.
    s.observe_pointer_motion(seat(), other);
    assert_eq!(s.content_hover(seat()), None);
    enter(&mut s, &b);
    assert!(
        s.departing_pointer_input(seat(), other)
            .unwrap()
            .hover
            .clear
            .is_some()
    );
}

#[test]
fn a_suppressed_button_cannot_take_hover_from_the_capturing_device() {
    let b = popout(hover());
    let a = DeviceId::from_raw(2);
    let other = DeviceId::from_raw(3);
    let mut s = ContentCaptureState::default();
    let down = send_from(&mut s, a, &b, 140.0, primary(true));
    assert_eq!(down.disposition, Disposition::Captured);
    let ignored = send_from(&mut s, other, &b, 140.0, primary(true));
    assert_eq!(ignored.disposition, Disposition::Consumed);
    assert_eq!(ignored.event, None);
    assert_eq!(ignored.hover, ContentHoverChange::default());
    assert_eq!(s.captured_content_target(seat()), Some(&b.targets[1]));
    assert_eq!(s.captured_content_target(SeatId::from_raw(9)), None);
    assert!(s.departing_pointer_input(seat(), other).is_none());
    s.remove_device(other);
    assert_eq!(
        refresh(&mut s, &b, 140.0).hover,
        ContentHoverChange::default()
    );
    assert_eq!(s.content_hover(seat()), Some(&b.targets[1]));
    let up = send_from(&mut s, a, &b, 140.0, primary(false));
    assert_eq!(up.disposition, Disposition::Activated(b.targets[1].clone()));
    assert_eq!(s.captured_content_target(seat()), None);
}

#[test]
fn removing_the_drag_owner_ends_the_original_capture_only_once() {
    let b = popout(Policy {
        hover: true,
        ..drag()
    });
    let mut s = ContentCaptureState::default();
    let a = DeviceId::from_raw(2);
    let other = DeviceId::from_raw(3);
    send_from(&mut s, a, &b, 140.0, primary(true));
    send_from(&mut s, other, &b, 140.0, primary(true));
    let gone = s.departing_pointer_input(seat(), a).unwrap();
    assert_eq!(gone.hover.clear, Some((b.grant, Cause::Interrupted)));
    assert_eq!(
        gone.event,
        Some(Event::End {
            target: b.targets[1].clone(),
            outcome: Outcome::Cancelled(Cause::Interrupted),
            drag: Some(Value { x: 64, y: 0 }),
        })
    );
    s.remove_device(a);
    assert_eq!(s.captured_content_target(seat()), None);
    assert!(s.departing_pointer_input(seat(), a).is_none());
    let debt = send_from(&mut s, other, &b, 140.0, primary(false));
    assert_eq!(debt.disposition, Disposition::Consumed);
    assert_eq!(debt.event, None);
    assert_eq!(refresh(&mut s, &b, 140.0).hover.over, None);
}

#[test]
fn replacement_under_a_still_pointer_requires_a_clear_before_a_new_over() {
    for change in 0..6 {
        let b = popout(hover());
        let mut s = ContentCaptureState::default();
        enter(&mut s, &b);
        let mut next = b.clone();
        match change {
            0 => next.targets[1].bounds_px.x += 1,
            1 => next.targets[1].target_generation += 1,
            2 => next.transform.viewport.x -= 1,
            3 => next.targets[1].pointer.hover = false,
            4 => next.targets[1].scale_generation += 1,
            _ => next.targets[1].allocation_logical.y += 1,
        }
        reconcile_content_continuity(Some(&b), &mut next);
        let change = refresh(&mut s, &next, 140.0).hover;
        assert_eq!(change.clear, Some((b.grant, Cause::Replaced)));
        assert_eq!(
            change.over.as_ref(),
            next.targets[1].pointer.hover.then_some(&next.targets[1])
        );
        assert_eq!(
            refresh(&mut s, &next, 140.0).hover,
            ContentHoverChange::default()
        );
    }
}

#[test]
fn a_non_hover_flag_change_cancels_the_press_but_preserves_hover() {
    let b = popout(hover());
    let mut s = ContentCaptureState::default();
    enter(&mut s, &b);
    send(&mut s, &b, 140.0, primary(true));
    let mut next = b.clone();
    next.targets[1].pointer.steps_vertical = false;
    reconcile_content_continuity(Some(&b), &mut next);
    assert!(!content_target_continues(&b.targets[1], &next.targets[1]));
    assert!(content_hover_continues(&b.targets[1], &next.targets[1]));
    let result = refresh(&mut s, &next, 140.0);
    assert_eq!(result.hover, ContentHoverChange::default());
    assert!(matches!(
        result.event,
        Some(Event::End {
            outcome: Outcome::Cancelled(Cause::Replaced),
            ..
        })
    ));
    assert_eq!(
        send(&mut s, &next, 140.0, primary(false)).disposition,
        Disposition::Consumed
    );
}

#[test]
fn a_frame_without_hover_cannot_restore_the_old_highlight_silently() {
    let b = popout(hover());
    let mut s = ContentCaptureState::default();
    enter(&mut s, &b);
    let mut middle = b.clone();
    middle.targets[1].pointer.hover = false;
    reconcile_content_continuity(Some(&b), &mut middle);
    let mut next = b.clone();
    reconcile_content_continuity(Some(&middle), &mut next);
    let result = refresh(&mut s, &next, 140.0);
    assert_eq!(result.hover.clear, Some((b.grant, Cause::Replaced)));
    assert_eq!(result.hover.over.as_ref(), Some(&next.targets[1]));
}

#[test]
fn dragging_off_clears_hover_and_release_inside_restores_it_with_the_final_value() {
    let mut b = popout(Policy {
        hover: true,
        ..drag()
    });
    b.targets[2].pointer.hover = true;
    let mut s = ContentCaptureState::default();
    enter(&mut s, &b);
    send(&mut s, &b, 140.0, primary(true));
    let leave = send(&mut s, &b, 180.0, Motion);
    assert_eq!(leave.hover.clear, Some((b.grant, Cause::Left)));
    assert_eq!(leave.hover.over, None);
    assert_eq!(leave.event, Some(Event::Drag(Value { x: 128, y: 0 })));
    let up = send(&mut s, &b, 125.0, primary(false));
    assert_eq!(up.hover.over.as_ref(), Some(&b.targets[1]));
    assert_eq!(up.hover.clear, None);
    assert_eq!(
        up.event,
        Some(Event::End {
            target: b.targets[1].clone(),
            outcome: Outcome::Inside,
            drag: Some(Value { x: 32, y: 0 })
        })
    );
    assert_eq!(up.disposition, Disposition::Consumed);
}

#[test]
fn cancelled_drag_ends_hover_and_retains_only_its_final_value() {
    for locked in [false, true] {
        let b = popout(Policy {
            hover: true,
            ..drag()
        });
        let mut s = ContentCaptureState::default();
        enter(&mut s, &b);
        send(&mut s, &b, 140.0, primary(true));
        let (end, cause) = if locked {
            (s.cancel_content_pointer(seat()), Cause::Interrupted)
        } else {
            let mut next = b.clone();
            next.targets[1].pointer.hover = false;
            reconcile_content_continuity(Some(&b), &mut next);
            (refresh(&mut s, &next, 140.0), Cause::Replaced)
        };
        assert_eq!(end.hover.clear, Some((b.grant, cause)));
        assert_eq!(end.hover.over, None);
        assert_eq!(
            end.event,
            Some(Event::End {
                target: b.targets[1].clone(),
                outcome: Outcome::Cancelled(cause),
                drag: Some(Value { x: 64, y: 0 })
            })
        );
        assert_eq!(s.cancel_content_pointer(seat()).event, None);
        assert_eq!(s.content_hover(seat()), None);
        if locked {
            enter(&mut s, &b);
        }
    }
}

#[test]
fn sweep_replaces_over_directly_until_leaving_the_last_hover_target() {
    let mut b = popout(hover());
    b.targets[2].pointer.hover = true;
    let mut s = ContentCaptureState::default();
    enter(&mut s, &b);
    let over = send(&mut s, &b, 180.0, Motion);
    assert_eq!(over.hover.clear, None);
    assert_eq!(over.hover.over.as_ref(), Some(&b.targets[2]));
    let none = send(&mut s, &b, 105.0, Motion);
    assert_eq!(none.hover.clear, Some((b.grant, Cause::Left)));
    assert_eq!(none.hover.over, None);
}

#[test]
fn dismissal_blocks_hover_until_release_and_withdrawal_in_either_order() {
    for released_first in [false, true] {
        let mut b = popout(hover());
        b.targets[0].pointer.hover = true;
        let closed = closed_bar(&b);
        let mut s = ContentCaptureState::default();
        enter(&mut s, &b);
        let down = send(&mut s, &b, 20.0, primary(true));
        assert!(matches!(down.disposition, Disposition::OutsideDismiss(_)));
        assert_eq!(down.hover.clear, Some((b.grant, Cause::Transient)));
        assert_eq!(down.hover.over, None);
        let resumed = if released_first {
            assert_eq!(send(&mut s, &b, 20.0, primary(false)).hover.over, None);
            refresh(&mut s, &closed, 20.0)
        } else {
            assert_eq!(refresh(&mut s, &closed, 20.0).hover.over, None);
            send(&mut s, &closed, 20.0, primary(false))
        };
        assert_eq!(resumed.hover.over.as_ref(), Some(&closed.targets[0]));
        assert_eq!(resumed.event, None);
    }
}

#[test]
fn a_press_on_the_owner_keeps_hover_only_until_release() {
    let mut b = popout(hover());
    b.targets[0].pointer.hover = true;
    let before = closed_bar(&b);
    let mut s = ContentCaptureState::default();
    assert_eq!(
        send(&mut s, &before, 20.0, primary(true))
            .hover
            .over
            .as_ref(),
        Some(&b.targets[0])
    );
    s.popouts_opened(OpenedPopouts::Of(b.grant));
    assert_eq!(
        refresh(&mut s, &b, 20.0).hover,
        ContentHoverChange::default()
    );
    let release = send(&mut s, &b, 20.0, primary(false));
    assert_eq!(release.hover.clear, Some((b.grant, Cause::Transient)));
    assert_eq!(
        release.disposition,
        Disposition::Activated(b.targets[0].clone())
    );
    assert!(matches!(
        release.event,
        Some(Event::End {
            outcome: Outcome::Inside,
            ..
        })
    ));
}

#[test]
fn a_popout_that_has_already_closed_still_interrupts_another_component() {
    let mut bar = component(5, 0);
    bar.targets[0].pointer = hover();
    let mut s = ContentCaptureState::default();
    send(&mut s, &bar, 20.0, primary(true));
    s.popouts_opened(OpenedPopouts::Of(popout(hover()).grant));
    let result = refresh(&mut s, &bar, 20.0);
    assert_eq!(result.hover.clear, Some((bar.grant, Cause::Transient)));
    assert_eq!(result.hover.over.as_ref(), Some(&bar.targets[0]));
    assert!(matches!(
        result.event,
        Some(Event::End {
            outcome: Outcome::Cancelled(Cause::Transient),
            ..
        })
    ));
}

#[test]
fn a_target_without_hover_clears_the_last_over_even_on_press_refusal() {
    let b = popout(hover());
    let mut s = ContentCaptureState::default();
    enter(&mut s, &b);
    let down = send(&mut s, &b, 180.0, primary(true));
    assert_eq!(down.hover.clear, Some((b.grant, Cause::Left)));
    assert_eq!(down.hover.over, None);
    s.refuse_content_press(seat());
    let up = send(&mut s, &b, 180.0, primary(false));
    assert_eq!(up.event, None);
    assert_eq!(up.disposition, Disposition::Consumed);
}

fn closed_bar(b: &PresentedContentBinding) -> PresentedContentBinding {
    let mut closed = b.clone();
    closed.popouts.clear();
    closed.targets.truncate(1);
    closed.allocations.truncate(1);
    closed
}

#[test]
fn a_dismissed_popout_cannot_take_a_second_press_while_still_visible() {
    let b = popout(hover());
    let mut s = ContentCaptureState::default();
    enter(&mut s, &b);
    send(&mut s, &b, 20.0, primary(true));
    send(&mut s, &b, 20.0, primary(false));
    for kind in [
        Motion,
        primary(true),
        primary(false),
        button(0x111, true),
        button(0x111, false),
        wheel(120, 0),
    ] {
        let r = send(&mut s, &b, 140.0, kind);
        assert_eq!(r.event, None, "{kind:?}");
        assert_eq!(r.disposition, Disposition::Consumed);
        assert_eq!(r.hover, ContentHoverChange::default());
    }
}

#[test]
fn a_dismissing_press_still_held_across_lock_keeps_hover_off_the_bar() {
    let mut b = popout(hover());
    b.targets[0].pointer.hover = true;
    let closed = closed_bar(&b);
    let mut s = ContentCaptureState::default();
    send(&mut s, &b, 20.0, primary(true));
    s.cancel_content_pointer(seat());
    assert_eq!(refresh(&mut s, &closed, 20.0).hover.over, None);
    let release = send(&mut s, &closed, 20.0, primary(false));
    assert_eq!(release.disposition, Disposition::Consumed);
    assert_eq!(release.hover.over.as_ref(), Some(&closed.targets[0]));
    assert_eq!(release.event, None);
}

#[test]
fn leaving_or_losing_a_held_bar_target_under_its_own_popout_has_its_own_cause() {
    for replace in [false, true] {
        let mut b = popout(hover());
        b.targets[0].pointer.hover = true;
        let mut s = ContentCaptureState::default();
        send(&mut s, &closed_bar(&b), 20.0, primary(true));
        s.popouts_opened(OpenedPopouts::Of(b.grant));
        assert_eq!(
            refresh(&mut s, &b, 20.0).hover,
            ContentHoverChange::default()
        );
        if replace {
            let mut next = b.clone();
            next.targets[0].target_generation += 1;
            reconcile_content_continuity(Some(&b), &mut next);
            let r = refresh(&mut s, &next, 20.0);
            assert_eq!(r.hover.clear, Some((b.grant, Cause::Replaced)));
            assert!(matches!(
                r.event,
                Some(Event::End {
                    outcome: Outcome::Cancelled(Cause::Replaced),
                    ..
                })
            ));
        } else {
            let r = send(&mut s, &b, 140.0, Motion);
            assert_eq!(r.hover.clear, Some((b.grant, Cause::Left)));
            assert_eq!(r.hover.over, None);
            let up = send(&mut s, &b, 20.0, primary(false));
            assert_eq!(up.disposition, Disposition::Activated(b.targets[0].clone()));
            assert_eq!(up.hover.clear, Some((b.grant, Cause::Transient)));
        }
    }
}

#[test]
fn a_covered_release_settles_only_its_exact_button_and_still_waits_for_withdrawal() {
    let mut b = popout(hover());
    b.targets[0].pointer.hover = true;
    let closed = closed_bar(&b);
    let device = DeviceId::from_raw(2);
    for removed in [false, true] {
        let mut s = ContentCaptureState::default();
        send(&mut s, &b, 20.0, primary(true));
        s.cancel_content_pointer(seat());
        s.observe_covered_release(SeatId::from_raw(2), device, 0x110);
        s.observe_covered_release(seat(), DeviceId::from_raw(3), 0x110);
        s.observe_covered_release(seat(), device, 0x111);
        assert_eq!(s.content_hover(seat()), None);
        let mut probe = s.clone();
        assert_eq!(refresh(&mut probe, &closed, 20.0).hover.over, None);
        if removed {
            s.remove_device(device);
        } else {
            s.observe_covered_release(seat(), device, 0x110);
        }
        assert_eq!(s.content_hover(seat()), None);
        assert_eq!(refresh(&mut s, &b, 140.0).hover.over, None);
        assert_eq!(send(&mut s, &b, 140.0, primary(true)).event, None);
        assert_eq!(send(&mut s, &b, 140.0, primary(false)).event, None);
        assert_eq!(
            refresh(&mut s, &closed, 20.0).hover.over.as_ref(),
            Some(&closed.targets[0])
        );
    }
}

#[test]
fn silent_release_never_changes_quarantine() {
    let mut s = ContentCaptureState::default();
    let b = popout(hover());
    let device = DeviceId::from_raw(2);
    let limit = sophia_engine::MAX_CONTENT_SUPPRESSED_BUTTONS_PER_SEAT as u32;
    for code in 0..=limit {
        send(&mut s, &b, 140.0, button(code, true));
    }
    assert!(s.holds_motion(seat(), device));
    s.observe_covered_release(seat(), device, limit);
    assert!(s.holds_motion(seat(), device));
}

#[test]
fn held_click_without_press_records_still_limits_hover_and_steps() {
    let mut b = popout(Policy {
        press: false,
        ..hover()
    });
    b.targets[2].pointer.hover = true;
    let mut s = ContentCaptureState::default();
    let down = send(&mut s, &b, 140.0, primary(true));
    assert_eq!(down.disposition, Disposition::Captured);
    assert_eq!(down.event, None);
    assert_eq!(down.hover.over.as_ref(), Some(&b.targets[1]));
    let off = send(&mut s, &b, 180.0, wheel(120, 0));
    assert_eq!(off.hover.clear, Some((b.grant, Cause::Left)));
    assert_eq!(off.hover.over, None);
    assert_eq!(off.event, None);
    let on = send(&mut s, &b, 140.0, wheel(120, 0));
    assert!(matches!(on.event, Some(Event::Steps { vertical: 1, .. })));
    let up = send(&mut s, &b, 140.0, primary(false));
    assert_eq!(up.event, None);
    assert_eq!(up.disposition, Disposition::Activated(b.targets[1].clone()));
}
