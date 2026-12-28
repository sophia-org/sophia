use super::*;

#[test]
fn only_clean_writable_can_submit() {
    assert!(!writable(PollFlags::empty()).unwrap());
    assert!(
        !writable(PollFlags::IN).unwrap(),
        "readable alone authorized a copy"
    );
    assert!(writable(PollFlags::OUT).unwrap());
    assert!(writable(PollFlags::IN | PollFlags::OUT).unwrap());
    for bad in [PollFlags::ERR, PollFlags::HUP, PollFlags::NVAL] {
        assert!(writable(bad | PollFlags::OUT).is_err());
    }
}

#[test]
fn only_exact_success_settles_a_submitted_copy() {
    assert_eq!(
        completed(Some(khronos_egl::CONDITION_SATISFIED)),
        Observation::Complete
    );
    assert_eq!(
        completed(Some(khronos_egl::TIMEOUT_EXPIRED)),
        Observation::Pending
    );
    for bad in [None, Some(0), Some(1)] {
        assert_eq!(completed(bad), Observation::Failed);
    }
}

#[test]
fn actual_bytes_cannot_consume_a_neighbours_limit() {
    const CAP: u64 = 4 * 1024 * 1024;
    assert_eq!(ceiling(CAP, CAP, 3 * CAP), Some(2 * CAP));
    assert_eq!(ceiling(2 * CAP, CAP, 3 * CAP), Some(3 * CAP));
    assert_eq!(ceiling(2 * CAP, CAP, 3 * CAP - 1), Some(3 * CAP - 1));
    assert_eq!(ceiling(3 * CAP, CAP, 3 * CAP), None);
    assert_eq!(ceiling(CAP, CAP + 1, 3 * CAP), None);
    assert_eq!(ceiling(CAP, CAP, 3 * CAP + 1), None);
    assert_eq!(ceiling(u64::MAX, CAP, 3 * CAP), None);
}
