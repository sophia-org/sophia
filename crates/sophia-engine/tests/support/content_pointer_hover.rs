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
        let mut closed = b.clone();
        closed.popouts.clear();
        closed.targets.truncate(1);
        closed.allocations.truncate(1);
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
    let mut before = b.clone();
    before.popouts.clear();
    before.targets.truncate(1);
    before.allocations.truncate(1);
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
