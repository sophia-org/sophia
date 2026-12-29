#![cfg(test)]
use super::super::{notable_record, reduced_record};

#[test]
fn gpu_panel_custody_outlives_recovery_without_counting_the_lent_extent_twice() {
    for line in [
        "sophia_panel_sheet schema=1 status=stop connection_epoch=3 content_grant_epoch=8 cause=verifier_missing",
        "sophia_panel_sheet schema=1 status=stop connection_epoch=3 content_grant_epoch=8 cause=verifier_timeout",
        "sophia_panel_sheet schema=1 status=stop connection_epoch=3 content_grant_epoch=8 cause=verifier_lost",
        "sophia_panel_sheet schema=1 status=start connection_epoch=3 content_grant_epoch=8 restart_scope=UNPROVEN",
        "sophia_panel_sheet schema=1 status=shown connection_epoch=3 content_grant_epoch=8 candidate=7 presentation_epoch=91",
        "sophia_panel_sheet schema=1 status=stop connection_epoch=3 content_grant_epoch=8 cause=copy_unknown",
        "sophia_panel_sheet schema=1 status=custody connection_epoch=3 content_grant_epoch=8 held=12582912 retained=184320",
        "sophia_panel_sheet schema=1 status=custody connection_epoch=3 content_grant_epoch=8 held=0 retained=184320",
        "sophia_panel_sheet schema=1 status=recovery connection_epoch=4 content_grant_epoch=9 candidate=1 presentation_epoch=93",
    ] {
        assert_eq!(reduced_record(line).as_deref(), Some(line));
        assert!(notable_record(line));
    }
    for line in [
        "sophia_panel_sheet schema=1 status=start connection_epoch=3 content_grant_epoch=8 restart_scope=PROVEN",
        "sophia_panel_sheet schema=1 status=custody connection_epoch=3 content_grant_epoch=8 held=12582913 retained=184320",
        "sophia_panel_sheet schema=1 status=custody connection_epoch=3 content_grant_epoch=8 held=0 retained=4194305",
        "sophia_panel_sheet schema=1 status=stop connection_epoch=3 content_grant_epoch=8 cause=lost detail=text",
        "sophia_panel_sheet schema=1 status=stop connection_epoch=3 cause=lost",
    ] {
        assert_eq!(reduced_record(line), None);
    }
}

#[test]
fn gpu_sheet_summary_preserves_cumulative_and_consecutive_lateness() {
    let base = "sophia_panel_sheet schema=1 status=summary connection_epoch=7 content_grant_epoch=5 copied=31 late=5 withdrawn=2 busy=1";
    for tail in ["streak=1 peak=2", "streak=3 peak=3"] {
        let record = format!("{base} {tail}");
        assert_eq!(reduced_record(&record).as_deref(), Some(record.as_str()));
        assert!(notable_record(&record));
    }
    for tail in [
        "streak=3 peak=1",
        "streak=0 peak=4",
        "peak=2",
        "streak=0 peak=2 note=extra",
    ] {
        assert_eq!(reduced_record(&format!("{base} {tail}")), None);
    }
}

#[test]
fn sheet_launch_records_do_not_invent_a_grant_before_reservation() {
    for cause in [
        "selected", "outputs", "program", "spent", "launch", "profile", "recovery", "owner",
    ] {
        let line = format!("sophia_panel_sheet schema=1 status=launch slot=0 cause={cause}");
        assert_eq!(reduced_record(&line).as_deref(), Some(line.as_str()));
        assert!(notable_record(&line));
    }
    for detail in [
        "slot=4 cause=selected",
        "slot=0 cause=launch detail=extra",
        "slot=0",
        "slot=0 cause=selected connection_epoch=0",
    ] {
        assert!(
            reduced_record(&format!(
                "sophia_panel_sheet schema=1 status=launch {detail}"
            ))
            .is_none()
        );
    }
}

#[test]
fn sheet_cadence_keeps_unknown_samples_and_rejects_impossible_totals() {
    let base =
        "sophia_panel_sheet schema=1 status=cadence connection_epoch=4 content_grant_epoch=8";
    for phase in ["setup", "ready", "copy", "retirement"] {
        let line = format!(
            "{base} phase={phase} measured=3 over_period=2 maximum_us=22148 unmeasured=1 partial=0"
        );
        assert_eq!(reduced_record(&line).as_deref(), Some(line.as_str()));
        assert!(notable_record(&line));
    }
    let line = format!(
        "{base} phase=retirement measured=0 over_period=0 maximum_us=0 unmeasured=1 partial=1"
    );
    assert_eq!(reduced_record(&line).as_deref(), Some(line.as_str()));
    for invalid in [
        line.replace("over_period=0", "over_period=1"),
        line.replace("maximum_us=0", "maximum_us=2"),
        line.replace("retirement", "unknown"),
        line.replace("partial=1", "partial=2"),
        format!("{line} extra=1"),
    ] {
        assert_eq!(reduced_record(&invalid), None);
    }
}
