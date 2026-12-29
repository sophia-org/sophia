#![cfg(test)]
use super::*;

fn id(number: u64) -> LiveNativeFrameIdentity {
    crate::NativeFrameOwner::new().frame(
        sophia_protocol::OutputId::from_raw(7),
        sophia_engine::RenderHeadId::from_raw(17),
        3,
        number,
    )
}
const PERIOD: Duration = Duration::from_millis(10);

#[test]
fn only_an_exact_native_completion_counts_and_retries_keep_the_first_start() {
    let a = id(1);
    begin();
    start(a, 1_000, PERIOD);
    completed(id(1), Some(2_000));
    start(a, 9_000, PERIOD);
    completed(a, Some(11_001));
    completed(a, Some(12_000));
    let result = finish().unwrap();
    assert_eq!(
        result[0],
        Frames {
            measured: 1,
            over_period: 1,
            maximum_us: 10_001,
            unmeasured: 0
        }
    );
    assert!(!active());
}

#[test]
fn multiple_work_phases_share_one_observation_but_quiet_frames_are_separate() {
    begin();
    let a = id(1);
    let b = id(2);
    start(a, 1_000, PERIOD);
    phase(Phase::Ready);
    phase(Phase::Copy);
    start(b, 3_000, PERIOD);
    phase(Phase::Ready);
    completed(a, Some(11_000));
    completed(b, Some(13_001));
    let c = id(3);
    start(c, 20_000, PERIOD);
    completed(c, Some(22_000));
    phase(Phase::Retirement);
    let d = id(4);
    start(d, 23_000, PERIOD);
    completed(d, Some(25_000));
    let [setup, ready, copy, retirement] = finish().unwrap();
    assert_eq!((setup.measured, setup.over_period), (1, 0));
    assert_eq!((copy.measured, copy.over_period), (2, 1));
    assert_eq!((ready.measured, ready.maximum_us), (1, 2_000));
    assert_eq!(retirement.measured, 1);
}

#[test]
fn missing_clock_reverse_time_unfinished_work_and_overflow_are_unknown() {
    assert!(!active());
    begin();
    for end in [None, Some(9)] {
        let f = id(1);
        start(f, 10, PERIOD);
        completed(f, end);
    }
    for n in 2..5 {
        start(id(n), n, PERIOD);
    }
    let result = finish().unwrap();
    assert_eq!(
        result[0],
        Frames {
            unmeasured: 5,
            ..Frames::default()
        }
    );
    assert!(finish().is_none());
}
