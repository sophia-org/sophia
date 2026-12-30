use sophia_session::diagnostics::reduced_record;

#[test]
fn desktop_profile_capture_retains_every_supported_source_mode() {
    for mode in [
        "user",
        "system",
        "explicit",
        "packaged-fallback",
        "packaged-promotion",
    ] {
        let record = format!(
            "sophia_live_desktop_profile schema=1 status=loaded mode={mode} generation=4 digest={}",
            "a".repeat(64)
        );
        assert_eq!(
            reduced_record(&format!("{record} path=/private/profile title=secret")),
            Some(record),
        );
    }
}

#[test]
fn desktop_profile_modes_do_not_admit_other_values_or_other_record_fields() {
    // Values retained elsewhere in diagnostics are not profile-source modes.
    for mode in ["private-label", "true", "loaded", "native", ""] {
        assert_eq!(
            reduced_record(&format!("sophia_live_desktop_profile schema=1 mode={mode}")),
            Some("sophia_live_desktop_profile schema=1".into()),
        );
    }
    assert_eq!(
        reduced_record("sophia_other mode=packaged-promotion"),
        Some("sophia_other".into()),
    );
}

#[test]
fn startup_evidence_preserves_only_the_measurements_of_its_own_record() {
    let ready = "sophia_live_session_startup schema=2 status=ready elapsed_msec=510 surface=true visual_detail=true presented=true outputs_ready=2/2 recovery_attempts=1";
    let profile = "sophia_live_desktop_profile schema=1 status=loaded mode=explicit sources=3";
    for record in [ready, profile] {
        assert_eq!(
            reduced_record(&format!("{record} title=private payload=42")),
            Some(record.into())
        );
    }
    for record in [
        "sophia_other outputs_ready=1/1 sources=3 recovery_attempts=1",
        "sophia_live_desktop_profile sources=0 sources=private sources=4294967296",
        "sophia_live_session_startup outputs_ready=2/1 outputs_ready=0/0 outputs_ready=1/foo recovery_attempts=2 visual_detail=private detail=true",
    ] {
        assert_eq!(
            reduced_record(record).unwrap(),
            record.split_once(' ').unwrap().0
        );
    }
}
