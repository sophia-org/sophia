#![cfg(test)]
use super::Timing;
use std::time::{Duration, Instant};

fn at() -> impl Fn(u64) -> Instant {
    let start = Instant::now();
    move |ms| start + Duration::from_millis(ms)
}

#[test]
fn silent_panel_wakes_at_the_strict_first_show_limit() {
    let t = at();
    let mut clock = Timing::new(t(0));
    assert!(!clock.needs_redraw());
    assert_eq!(clock.deadline(), Some(t(10_000)));
    assert_eq!(clock.expired(t(9_999)), None);
    clock.shown(t(10_000));
    assert_eq!(clock.expired(t(10_000)), Some("first_shown"));
    clock.lock(t(10_000));
    assert_eq!(clock.expired(t(20_000)), Some("first_shown"));
}

#[test]
fn idle_after_display_then_silent_after_unlock() {
    let t = at();
    let mut clock = Timing::new(t(0));
    clock.shown(t(9_999));
    clock.unlock(t(20_000));
    assert_eq!(clock.deadline(), None);
    assert!(!clock.needs_redraw());
    clock.lock(t(30_000));
    clock.unlock(t(40_000));
    assert!(clock.needs_redraw());
    clock.requested();
    clock.unlock(t(45_000));
    assert!(!clock.needs_redraw());
    assert_eq!(clock.deadline(), Some(t(50_000)));
    assert_eq!(clock.expired(t(50_000)), Some("first_shown"));
}

#[test]
fn repeated_locks_preserve_remaining_time_and_replace_redraw_demand() {
    let t = at();
    let mut clock = Timing::new(t(0));
    clock.lock(t(6_000));
    clock.lock(t(8_000));
    assert!(clock.locked());
    clock.shown(t(9_000));
    assert_eq!(clock.deadline(), None);
    assert_eq!(clock.expired(t(30_000)), None);
    clock.unlock(t(30_000));
    clock.shown(t(31_000)); // No fresh request has been sent yet.
    assert!(clock.needs_redraw());
    assert_eq!(clock.deadline(), Some(t(34_000)));
    clock.lock(t(33_000));
    assert!(!clock.needs_redraw());
    clock.unlock(t(50_000));
    assert!(clock.needs_redraw());
    clock.requested();
    clock.lock(t(50_500));
    clock.unlock(t(70_000));
    assert!(clock.needs_redraw());
    clock.requested();
    assert_eq!(clock.deadline(), Some(t(70_500)));
    clock.shown(t(70_499));
    assert_eq!(clock.deadline(), None);
    assert_eq!(clock.expired(t(80_000)), None);
}

#[test]
fn only_timely_completion_resets_the_late_streak() {
    let t = at();
    let mut clock = Timing::new(t(0));
    for _ in 0..3 {
        clock.late();
        clock.late();
        assert_eq!(clock.expired(t(1)), None);
        clock.timely();
    }
    clock.late();
    clock.lock(t(2));
    // Withdrawn work reports neither a timely nor a late completion.
    clock.unlock(t(3));
    clock.late();
    assert_eq!(clock.expired(t(4)), None);
    clock.late();
    assert_eq!(clock.expired(t(5)), Some("late_copies"));
}

#[test]
fn a_second_lock_does_not_buy_another_refresh_budget() {
    let t = at();
    let mut clock = Timing::new(t(0));
    clock.shown(t(1));
    clock.lock(t(2));
    clock.unlock(t(3));
    clock.requested();
    clock.lock(t(10_002));
    clock.unlock(t(60_000));
    assert!(clock.needs_redraw());
    assert_eq!(clock.deadline(), Some(t(60_001)));
    assert_eq!(clock.expired(t(60_001)), Some("first_shown"));
}
