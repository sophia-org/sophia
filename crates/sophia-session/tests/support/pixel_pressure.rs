#![cfg(test)]
use super::*;

fn load(current: u64) -> Sample {
    Sample {
        current,
        limit: 1000,
        ..Default::default()
    }
}

#[test]
fn thresholds_are_inclusive_and_recovery_requires_four_quiet_ticks() {
    let mut g = Gauge::new();
    for (current, expected) in [
        (849, Normal),
        (850, Restricted),
        (949, Restricted),
        (950, Critical),
        (750, Critical),
    ] {
        assert_eq!(g.observe(Some(load(current)), true).0, expected);
    }
    for _ in 0..24 {
        assert_eq!(g.observe(Some(load(100)), false).0, Critical);
    }
    for _ in 0..3 {
        assert_eq!(g.observe(Some(load(749)), true).0, Critical);
    }
    assert_eq!(g.observe(Some(load(750)), true).0, Critical);
    for _ in 0..3 {
        assert_eq!(g.observe(Some(load(749)), true).0, Critical);
    }
    assert_eq!(g.observe(Some(load(749)), true).0, Normal);
}

#[test]
fn high_and_hard_events_are_deltas_and_a_lost_sample_fails_closed() {
    let mut g = Gauge::new();
    let mut s = Sample {
        high: 60,
        hard: [9, 2, 1],
        ..load(45)
    };
    assert_eq!(g.observe(Some(s), false).0, Normal);
    s.high += 1;
    assert_eq!(g.observe(Some(s), false).0, Restricted);
    for _ in 0..HEALTHY {
        g.observe(Some(s), true);
    }
    assert_eq!(g.state, Normal);
    for i in 0..3 {
        s.hard[i] += 1;
        assert_eq!(g.observe(Some(s), false).0, Critical);
        for _ in 0..HEALTHY {
            g.observe(Some(s), true);
        }
        assert_eq!(g.state, Normal);
    }
    assert_eq!(g.observe(None, true), (Critical, 0));
    for _ in 0..3 {
        assert_eq!(g.observe(Some(s), true).0, Critical);
    }
    assert_eq!(g.observe(Some(s), true).0, Normal);
    s.high = 1;
    assert_eq!(g.observe(Some(s), false).0, Critical);
}

#[test]
fn projection_is_checked_without_spending_headroom_and_stale_samples_expire() {
    let v = Snapshot::default();
    assert!(!v.accepts(Duration::ZERO, 0));
    v.publish(PERIOD, NEW_LANE);
    for _ in 0..2000 {
        assert!(!v.accepts(PERIOD, NEW_LANE));
    }
    assert!(v.accepts(PERIOD + FRESH, NEW_LANE - 1));
    assert!(!v.accepts(PERIOD + FRESH + Duration::from_millis(1), 0));
    v.publish(PERIOD + FRESH, MASK * KIB + KIB);
    assert!(v.accepts(PERIOD + FRESH, NEW_LANE));
    v.publish(PERIOD + FRESH, 0);
    assert!(!v.accepts(PERIOD + FRESH, 0));
}
