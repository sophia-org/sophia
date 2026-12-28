//! Time is given; no DRM device is exercised.

use super::leaving::NativeLeaving;
use std::time::{Duration, Instant};

const fn msec(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[test]
fn an_owner_without_a_late_picture_stops_at_once_and_waits_for_the_last_one() {
    let start = Instant::now();
    let mut leaving = NativeLeaving::default();
    assert!(!leaving.left(start, &[], false), "nobody asked");
    assert!(leaving.stop(start, &[msec(4)]));
    assert!(!leaving.left(start, &[msec(4)], false));
    assert!(
        !leaving.left(start + msec(12), &[], true),
        "a cleanup is owed"
    );
    assert!(leaving.left(start + msec(12), &[], false));
}

#[test]
fn a_late_picture_holds_the_stop_and_an_overdue_one_does_not() {
    let start = Instant::now();
    let mut leaving = NativeLeaving::default();
    assert!(!leaving.stop(start, &[msec(4), msec(600)]));
    assert!(!leaving.stop(start + msec(9_300), &[msec(4), msec(9_900)]));
    assert!(leaving.stop(start + msec(9_400), &[msec(4), msec(10_000)]));
    let now = start + msec(9_410);
    assert!(!leaving.left(now, &[msec(14), msec(10_010)], false));
    assert!(leaving.left(now, &[msec(10_010)], false));

    // The watchdog has named it before anyone asked.
    let mut leaving = NativeLeaving::default();
    assert!(leaving.stop(start, &[msec(10_000)]));
    assert!(leaving.left(start, &[msec(10_000)], false));
}

#[test]
fn a_stop_is_final_and_its_last_picture_gets_its_whole_time() {
    let start = Instant::now();
    let mut leaving = NativeLeaving::default();
    assert!(leaving.stop(start, &[msec(1)]));
    assert!(leaving.stop(start + msec(700), &[msec(701)]), "late since");
    assert!(!leaving.left(start + msec(9_998), &[msec(9_999)], false));
    assert!(leaving.left(start + msec(9_999), &[msec(10_000)], false));
}

#[test]
fn neither_stage_lasts_longer_than_its_limit() {
    let start = Instant::now();
    let mut leaving = NativeLeaving::default();
    // Monitors that are late in turn.
    assert!(!leaving.stop(start, &[msec(600)]));
    assert!(!leaving.stop(start + msec(9_999), &[msec(600)]));
    assert!(leaving.stop(start + msec(10_000), &[msec(600)]));
    // A cleanup that never ends.
    assert!(!leaving.left(start + msec(19_999), &[], true));
    assert!(leaving.left(start + msec(20_000), &[], true));
}

#[test]
fn an_owner_whose_topology_is_given_up_stops_at_once_and_waits_until_the_picture_is_overdue() {
    let start = Instant::now();
    let mut leaving = NativeLeaving::default();
    leaving.give_up(start);
    assert!(leaving.stopped());
    // A late picture does not let it draw again.
    assert!(leaving.stop(start, &[msec(2_000)]));
    assert!(!leaving.left(start, &[msec(2_000)], false));
    assert!(leaving.left(start + msec(8_000), &[msec(10_000)], false));
}

#[test]
fn an_owner_whose_topology_is_given_up_never_draws_again() {
    let start = Instant::now();
    let mut leaving = NativeLeaving::default();
    leaving.stop(start, &[]);
    leaving.stay();
    assert!(!leaving.stopped(), "an ordinary stop can be taken back");
    // The seat goes away or the session ends before another owner is there.
    leaving.give_up(start);
    leaving.stay();
    assert!(leaving.stopped());
}
