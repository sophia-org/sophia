//! Presented popout at logical x 100..200, with a track at 110..170.
//! The output starts at (-500, 80) and the allocation is scaled by two.
use super::{bar_with_popout, component};
use InputEventKind::PointerMotion as Motion;
use sophia_engine::{
    ContentCaptureState, ContentDragValue as Value, ContentPointerCause as Cause,
    ContentPointerDisposition as Disposition, ContentPointerEvent as Event, ContentPointerInput,
    ContentPointerPolicy as Policy, ContentPressOutcome as Outcome, PresentedContentBinding,
    reconcile_content_continuity, resolve_content_pointer_input,
};
use sophia_protocol::{DeviceId, InputEventKind, Point, SeatId};

fn seat() -> SeatId {
    SeatId::from_raw(1)
}

fn point(x: f64) -> Option<Point> {
    Some(Point {
        x: x - 500.0,
        y: 90.0,
    })
}

fn button(button: u32, pressed: bool) -> InputEventKind {
    InputEventKind::PointerButton { button, pressed }
}

fn primary(pressed: bool) -> InputEventKind {
    button(0x110, pressed)
}

fn wheel(vertical_v120: i32, horizontal_v120: i32) -> InputEventKind {
    InputEventKind::PointerAxis {
        vertical_v120,
        horizontal_v120,
    }
}

fn policy() -> Policy {
    Policy {
        press: true,
        steps_vertical: true,
        steps_horizontal: true,
        ..Policy::default()
    }
}

fn drag() -> Policy {
    Policy {
        drag_x: true,
        drag_axis_steps: 128,
        ..policy()
    }
}

fn popout(pointer: Policy) -> PresentedContentBinding {
    let mut b = bar_with_popout();
    b.targets[0].pointer = policy();
    let mut track = b.targets[0].clone();
    (
        track.allocation,
        track.allocation_logical,
        track.allocation_pixel,
    ) = b.allocations[1];
    track.bounds_px.x = 20;
    track.bounds_px.width = 120;
    track.target_id = 2;
    track.pointer = pointer;
    let mut other = track.clone();
    other.pointer = policy();
    other.target_id = 3;
    other.bounds_px.x = 140;
    other.bounds_px.width = 60;
    b.targets.extend([track, other]);
    reconcile_content_continuity(None, &mut b);
    b
}

fn send(
    s: &mut ContentCaptureState,
    b: &PresentedContentBinding,
    x: f64,
    kind: InputEventKind,
) -> ContentPointerInput {
    send_from(s, DeviceId::from_raw(2), b, x, kind)
}

fn send_from(
    s: &mut ContentCaptureState,
    device: DeviceId,
    b: &PresentedContentBinding,
    x: f64,
    kind: InputEventKind,
) -> ContentPointerInput {
    resolve_content_pointer_input(
        s,
        seat(),
        device,
        kind,
        point(x),
        std::slice::from_ref(b),
        None,
        false,
    )
}

fn refresh(
    s: &mut ContentCaptureState,
    b: &PresentedContentBinding,
    x: f64,
) -> ContentPointerInput {
    s.refresh_content_pointer(seat(), point(x), std::slice::from_ref(b), None)
}

#[test]
fn popout_drag_uses_the_track_and_ends_outside_without_activation() {
    let mut s = ContentCaptureState::default();
    let b = popout(drag());
    let target = b.targets[1].clone();
    let down = send(&mut s, &b, 110.0, primary(true));
    assert_eq!(down.disposition, Disposition::Captured);
    assert_eq!(
        down.event,
        Some(Event::Press {
            target: target.clone(),
            drag: Some(Value { x: 0, y: 0 })
        })
    );
    for (x, value) in [(140.0, 64), (270.0, 128), (-15.0, 0)] {
        assert_eq!(
            send(&mut s, &b, x, Motion).event,
            Some(Event::Drag(Value { x: value, y: 0 }))
        );
    }
    let up = send(&mut s, &b, 180.0, primary(false));
    assert_eq!(
        up.event,
        Some(Event::End {
            target,
            outcome: Outcome::Outside,
            drag: Some(Value { x: 128, y: 0 })
        })
    );
    assert_eq!(up.disposition, Disposition::Consumed);
    assert_eq!(send(&mut s, &b, 140.0, primary(false)).event, None);
}

#[test]
fn repaint_preserves_drag_and_final_value_even_without_another_motion() {
    for (drag_x, drag_y) in [(true, false), (false, true), (true, true)] {
        let mut s = ContentCaptureState::default();
        let b = popout(Policy {
            drag_x,
            drag_y,
            ..drag()
        });
        let value = Some(Value {
            x: if drag_x { 64 } else { 0 },
            y: if drag_y { 32 } else { 0 },
        });
        let target = b.targets[1].clone();
        let down = send(&mut s, &b, 140.0, primary(true));
        assert_eq!(
            down.event,
            Some(Event::Press {
                target: target.clone(),
                drag: value
            })
        );
        let mut next = b.clone();
        next.candidate_generation += 1;
        next.presentation_epoch += 1;
        for t in &mut next.targets {
            t.candidate_generation += 1;
            t.presentation_epoch += 1;
        }
        reconcile_content_continuity(Some(&b), &mut next);
        assert_eq!(refresh(&mut s, &next, 140.0).event, None);
        let up = send(&mut s, &next, 140.0, primary(false));
        assert_eq!(
            up.event,
            Some(Event::End {
                target,
                outcome: Outcome::Inside,
                drag: value
            })
        );
        assert_eq!(up.disposition, Disposition::Consumed);
    }
}

#[test]
fn lock_or_replacement_ends_once_on_the_original_axes_before_release() {
    for change in 0..9 {
        let mut s = ContentCaptureState::default();
        let b = popout(drag());
        send(&mut s, &b, 110.0, primary(true));
        send(&mut s, &b, 140.0, Motion);
        let mut next = b.clone();
        let t = &mut next.targets[1];
        match change {
            0 => t.pointer.drag_x = false,
            1 => t.pointer.drag_y = true,
            2 => t.pointer.steps_vertical = false,
            3 => t.target_generation += 1,
            4 => t.bounds_px.x += 1,
            5 => next.targets.clear(),
            6 => next.transform.layout_generation += 1,
            7 => next.authority_current = false,
            _ => (),
        }
        reconcile_content_continuity(Some(&b), &mut next);
        let (end, why) = if change == 8 {
            (s.cancel_content_pointer(seat()), Cause::Interrupted)
        } else {
            (refresh(&mut s, &next, 125.0), Cause::Replaced)
        };
        assert_eq!(
            end.event,
            Some(Event::End {
                target: b.targets[1].clone(),
                outcome: Outcome::Cancelled(why),
                drag: Some(Value { x: 64, y: 0 })
            }),
            "{change}"
        );
        assert_eq!(s.cancel_content_pointer(seat()).event, None);
        let up = send(&mut s, &b, 140.0, primary(false));
        assert_eq!(up.event, None);
        assert_eq!(up.disposition, Disposition::Consumed);
    }
}

#[test]
fn a_missing_frame_or_a_temporary_flag_change_breaks_a_press_without_input() {
    for remove in [false, true] {
        let mut s = ContentCaptureState::default();
        let b = popout(policy());
        send(&mut s, &b, 120.0, primary(true));
        let mut middle = b.clone();
        if remove {
            middle.targets.clear()
        } else {
            middle.targets[1].pointer.steps_horizontal = false
        }
        reconcile_content_continuity(Some(&b), &mut middle);
        let mut last = b.clone();
        reconcile_content_continuity(Some(&middle), &mut last);
        let up = send(&mut s, &last, 120.0, primary(false));
        assert_eq!(up.disposition, Disposition::Cancelled);
        assert!(matches!(
            up.event,
            Some(Event::End {
                outcome: Outcome::Cancelled(Cause::Replaced),
                drag: None,
                ..
            })
        ));
    }
}

#[test]
fn only_same_target_steps_survive_a_non_drag_hold() {
    let mut s = ContentCaptureState::default();
    let b = popout(policy());
    let target = b.targets[1].clone();
    assert_eq!(
        send(&mut s, &b, 120.0, primary(true)).event,
        Some(Event::Press {
            target: target.clone(),
            drag: None
        })
    );
    assert_eq!(
        send(&mut s, &b, 120.0, wheel(240, -120)).event,
        Some(Event::Steps {
            target: target.clone(),
            vertical: 2,
            horizontal: -1
        })
    );
    let away = send(&mut s, &b, 180.0, wheel(180, 0));
    assert_eq!(away.event, None);
    assert!(away.discard_steps);
    assert_eq!(send(&mut s, &b, 120.0, wheel(60, 0)).event, None);
    let up = send(&mut s, &b, 120.0, primary(false));
    assert_eq!(up.disposition, Disposition::Activated(target.clone()));
    assert_eq!(
        up.event,
        Some(Event::End {
            target,
            outcome: Outcome::Inside,
            drag: None
        })
    );
    assert_eq!(send(&mut s, &b, 180.0, wheel(60, 0)).event, None);
}

#[test]
fn a_fraction_from_another_mouse_leaves_pending_steps_with_their_source() {
    let b = popout(policy());
    let a = DeviceId::from_raw(2);
    let other = DeviceId::from_raw(3);
    let mut s = ContentCaptureState::default();
    // The first is on the wire and the second can still be waiting in Session.
    for _ in 0..2 {
        let step = send_from(&mut s, a, &b, 140.0, wheel(120, 0));
        assert!(matches!(step.event, Some(Event::Steps { vertical: 1, .. })));
        assert!(!step.discard_steps);
    }
    let half = send_from(&mut s, other, &b, 140.0, wheel(60, 0));
    assert_eq!(half.event, None);
    assert!(!half.discard_steps);

    let mut reverse = s.clone();
    assert!(s.departing_pointer_input(seat(), a).unwrap().discard_steps);
    s.remove_device(a);
    assert!(!refresh(&mut s, &b, 140.0).discard_steps);
    let next = send_from(&mut s, other, &b, 140.0, wheel(60, 0));
    assert!(matches!(next.event, Some(Event::Steps { vertical: 1, .. })));

    assert!(reverse.departing_pointer_input(seat(), other).is_none());
    reverse.remove_device(other);
    assert!(!refresh(&mut reverse, &b, 140.0).discard_steps);
    assert!(
        reverse
            .departing_pointer_input(seat(), a)
            .unwrap()
            .discard_steps
    );
    reverse.remove_device(a);
    let fresh = send_from(&mut reverse, other, &b, 140.0, wheel(60, 0));
    assert_eq!(fresh.event, None);
}

#[test]
fn the_first_whole_step_from_a_new_wheel_starts_a_separate_count() {
    let b = popout(policy());
    let mut s = ContentCaptureState::default();
    let a = DeviceId::from_raw(2);
    let other = DeviceId::from_raw(3);
    send_from(&mut s, a, &b, 140.0, wheel(120, 0));
    let step = send_from(&mut s, other, &b, 140.0, wheel(0, -120));
    assert!(step.discard_steps);
    assert!(matches!(
        step.event,
        Some(Event::Steps {
            vertical: 0,
            horizontal: -1,
            ..
        })
    ));
    assert!(s.departing_pointer_input(seat(), a).is_none());
    s.remove_device(a);
    assert!(!refresh(&mut s, &b, 140.0).discard_steps);
    assert!(
        s.departing_pointer_input(seat(), other)
            .unwrap()
            .discard_steps
    );
}

#[test]
fn admitted_drag_drops_all_wheel_input_until_fresh_steps_after_the_end() {
    let mut s = ContentCaptureState::default();
    let b = popout(Policy {
        steps_horizontal: false,
        ..drag()
    });
    let target = b.targets[1].clone();
    let step = Some(Event::Steps {
        target,
        vertical: 1,
        horizontal: 0,
    });
    assert_eq!(send(&mut s, &b, 120.0, wheel(180, 240)).event, step);
    let down = send(&mut s, &b, 120.0, primary(true));
    assert!(!down.discard_steps);
    assert!(matches!(
        down.event,
        Some(Event::Press { drag: Some(_), .. })
    ));
    for x in [120.0, 180.0, 121.0] {
        assert_eq!(send(&mut s, &b, x, wheel(180, 0)).event, None);
    }
    assert_eq!(
        send(&mut s, &b, 120.0, primary(false)).disposition,
        Disposition::Consumed
    );
    assert_eq!(send(&mut s, &b, 120.0, wheel(60, 0)).event, None);
    assert_eq!(send(&mut s, &b, 120.0, wheel(60, 0)).event, step);
}

#[test]
fn refused_drag_keeps_the_fraction_and_swallows_only_its_release() {
    let mut s = ContentCaptureState::default();
    let b = popout(drag());
    assert_eq!(send(&mut s, &b, 120.0, wheel(60, 0)).event, None);
    assert!(!send(&mut s, &b, 120.0, primary(true)).discard_steps);
    s.refuse_content_press(seat());
    let step = send(&mut s, &b, 120.0, wheel(60, 0));
    assert!(!step.discard_steps);
    assert!(matches!(step.event, Some(Event::Steps { vertical: 1, .. })));
    let up = send(&mut s, &b, 120.0, primary(false));
    assert_eq!(up.disposition, Disposition::Consumed);
    assert_eq!(up.event, None);
}

#[test]
fn steps_stay_bounded_and_never_escape_a_popout_or_survive_interruptions() {
    let b = popout(policy());
    for action in 0..4 {
        let mut s = ContentCaptureState::default();
        assert_eq!(send(&mut s, &b, 10.0, wheel(120, 120)).event, None);
        assert!(matches!(
            send(&mut s, &b, 120.0, wheel(i32::MAX, i32::MIN)).event,
            Some(Event::Steps {
                vertical: 16,
                horizontal: -16,
                ..
            })
        ));
        let mut next = b.clone();
        let clear = match action {
            0 => s.cancel_content_pointer(seat()),
            1 => send(&mut s, &b, 181.0, Motion),
            _ => {
                if action == 2 {
                    next.targets[1].pointer.steps_horizontal = false
                } else {
                    next.targets[1].target_generation += 1
                }
                reconcile_content_continuity(Some(&b), &mut next);
                refresh(&mut s, &next, 120.0)
            }
        };
        assert!(clear.discard_steps);
        assert_eq!(send(&mut s, &next, 120.0, wheel(119, -119)).event, None);
    }
}

#[test]
fn secondary_is_one_release_action_only_on_non_drag_press_targets() {
    for (flags, accepted) in [
        (policy(), true),
        (drag(), false),
        (Policy::default(), false),
    ] {
        let mut s = ContentCaptureState::default();
        let b = popout(flags);
        assert_eq!(send(&mut s, &b, 120.0, button(0x111, true)).event, None);
        let up = send(&mut s, &b, 120.0, button(0x111, false));
        assert_eq!(
            up.event,
            accepted.then(|| Event::Secondary(b.targets[1].clone()))
        );
        assert_eq!(up.disposition, Disposition::Consumed);
    }
}

#[test]
fn another_popout_cancels_immediately_and_keeps_the_release() {
    let mut s = ContentCaptureState::default();
    let mut bar = component(3, 0);
    bar.targets[0].pointer = policy();
    send(&mut s, &bar, 20.0, primary(true));
    let away = popout(policy());
    let end =
        s.refresh_content_pointer(seat(), point(20.0), std::slice::from_ref(&bar), Some(&away));
    assert!(matches!(
        end.event,
        Some(Event::End {
            outcome: Outcome::Cancelled(Cause::Transient),
            ..
        })
    ));
    assert_eq!(
        send(&mut s, &bar, 20.0, primary(false)).disposition,
        Disposition::Consumed
    );
}

#[path = "content_pointer_hover.rs"]
mod hover;

#[path = "content_pointer_quarantine.rs"]
mod quarantine;
