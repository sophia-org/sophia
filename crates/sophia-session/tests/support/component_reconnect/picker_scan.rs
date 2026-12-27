//! t502: the initial catalog scan can cost the launcher, never the login. The
//! owner loop ends the login on any error of `visit_scan`, so each visit here
//! must succeed, and the real service pass must go on beside it.
use super::*;

fn visit(h: &mut Harness) -> bool {
    h.catalog
        .visit_scan(&h.config, &mut h.launches, Path::new("/nonexistent"))
        .expect("a catalog scan must not end the login")
}

/// One service pass with only the launcher free to start. Returns whether the
/// scheduler selected it.
fn launcher_selected(h: &mut Harness) -> bool {
    h.owner.retry_at[0] = Some(Instant::now() + Duration::from_secs(60));
    h.owner.retry_at[1] = None;
    h.service();
    h.owner.last_start_slot() == Some(1)
}

fn scan_records(scenario: impl FnOnce()) -> Option<Vec<String>> {
    records_where(scenario, |line| {
        line.starts_with("sophia_shell_component_catalog ")
    })
}

#[test]
fn a_late_scan_is_recorded_once_and_the_launcher_follows_it() {
    let Some(rows) = scan_records(|| {
        let mut h = unscanned();
        assert!(!visit(&mut h));
        assert!(!launcher_selected(&mut h));
        h.catalog.age_scan(Duration::from_secs(5));
        let deadline = Instant::now() + Duration::from_secs(3);
        while !visit(&mut h) {
            assert!(!launcher_selected(&mut h));
            assert!(Instant::now() < deadline, "catalog scan missing");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(launcher_selected(&mut h));
    }) else {
        return;
    };
    assert_eq!(
        rows,
        [
            "sophia_shell_component_catalog schema=1 status=late generation=1",
            "sophia_shell_component_catalog schema=1 status=built generation=1 entries=1",
        ]
    );
}

#[test]
fn a_failed_scan_leaves_only_the_launcher_off() {
    let Some(rows) = scan_records(|| {
        let mut unreadable = unscanned();
        let catalog = unreadable.config.application_catalog.as_mut().unwrap();
        catalog.terminal = Some("absent".into());
        let mut unconfigured = unscanned();
        unconfigured.config.application_catalog = None;
        for mut h in [unreadable, unconfigured] {
            let deadline = Instant::now() + Duration::from_secs(3);
            while !h.catalog.scan_failed() {
                assert!(!visit(&mut h));
                assert!(Instant::now() < deadline, "scan failure missing");
                std::thread::sleep(Duration::from_millis(1));
            }
            for _ in 0..3 {
                assert!(!visit(&mut h));
                assert!(!launcher_selected(&mut h));
            }
            let mut failures = Vec::new();
            h.catalog.stop(&mut h.launches, &mut failures);
            assert!(failures.is_empty(), "{failures:?}");
        }
    }) else {
        return;
    };
    assert_eq!(
        rows,
        [
            "sophia_shell_component_catalog schema=1 status=failed generation=1 cause=scan",
            "sophia_shell_component_catalog schema=1 status=failed generation=1 cause=start",
        ]
    );
}
