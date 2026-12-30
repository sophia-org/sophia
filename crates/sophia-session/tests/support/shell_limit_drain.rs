#![cfg(test)]
use super::*;

#[test]
fn a_populated_leaf_waits_for_a_later_visit() {
    let now = Instant::now();
    let deadline = now + Duration::from_secs(2);
    let mut probes = 0;
    let mut probe = || {
        probes += 1;
        if probes < 2 {
            Err(io::ErrorKind::WouldBlock.into())
        } else {
            Ok(())
        }
    };
    assert!(check(deadline, now, &mut probe).is_none());
    check(deadline, now + Duration::from_millis(10), probe)
        .unwrap()
        .unwrap();
    assert_eq!(probes, 2);
}

#[test]
fn a_failed_check_or_expired_drain_cannot_report_clean_retirement() {
    let end = Instant::now();
    for kind in [io::ErrorKind::PermissionDenied, io::ErrorKind::InvalidData] {
        let error = check(end, end - Duration::from_millis(1), || Err(kind.into()));
        assert_eq!(error.unwrap().unwrap_err().kind(), kind);
    }
    let error = check(end, end, || panic!("retried after the deadline"));
    assert_eq!(error.unwrap().unwrap_err().kind(), io::ErrorKind::TimedOut);
}
