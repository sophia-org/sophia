use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::sync::Arc;

use sophia_session::diagnostics::{Capture, Retention, Store, capture_line, reduced_record};

#[test]
fn x_lifecycle_records_keep_bounded_identity_and_exact_delivery_stage() {
    for record in [
        "sophia_x_window_lifecycle schema=1 client=2 transaction=9 sequence=4 major=1 surface=5 generation=1 window_token=99 requested_kind=input_only role=ClientPositioned mapped=false width=1 height=1",
        "sophia_x_present_submission schema=1 client=3 transaction=10 window_token=99 pixmap_token=88 serial=1 pending_count=3 status=accepted",
        "sophia_x_present_copy schema=1 status=skipped cause=changed_meanwhile client=3 window_token=99 unreported=2",
        "sophia_x_present_delivery schema=1 client=3 transaction=0 sequence=4 window_token=99 subscription_token=77 pixmap_token=88 serial=1 kind=idle status=written",
    ] {
        assert_eq!(
            reduced_record(&format!("{record} xid=123 title=secret payload=456 x=321")),
            Some(record.into())
        );
    }
    assert_eq!(
        reduced_record(
            "sophia_x_present_delivery serial=4294967296 window_token=18446744073709551616 status=private_text kind=private_text sequence=-1"
        ),
        Some("sophia_x_present_delivery".into())
    );
    assert_eq!(
        reduced_record(
            "sophia_x_window_lifecycle status=written requested_kind=private_text width=65536"
        ),
        Some("sophia_x_window_lifecycle".into())
    );
}

#[test]
fn device_records_keep_identity_capabilities_and_what_a_departure_released() {
    for record in [
        "sophia_live_session_input_device schema=1 status=added device=256 keyboard=true pointer=false touch=false virtual=false source=udev",
        "sophia_live_session_input_device schema=1 status=key_observed device=256",
        "sophia_live_session_input_device schema=1 status=removed device=256 released=1",
        "sophia_live_session_input_device schema=1 status=summary fallbacks=0",
        "sophia_live_session_keys schema=1 status=released reason=device_removed device=256 count=1",
        "sophia_live_session_keys schema=1 status=released reason=input_reopened scope=all count=2",
        "sophia_live_session_keys schema=1 status=released reason=seat_release surface=7 count=1",
    ] {
        assert_eq!(
            reduced_record(&format!(
                "{record} name=secret path=/dev/input/event5 sysname=event5"
            )),
            Some(record.into()),
            "{record}"
        );
    }
    assert_eq!(
        reduced_record(
            "sophia_live_session_input_device status=private_text device=event5 source=/dev/input virtual=maybe released=-1"
        ),
        Some("sophia_live_session_input_device".into())
    );
    assert_eq!(
        reduced_record("sophia_live_session_keys status=held reason=unbounded_secret"),
        Some("sophia_live_session_keys".into())
    );
}

#[test]
fn the_end_of_a_logouts_wait_is_kept() {
    for reason in ["ended", "time", "again", "seat"] {
        let record = format!(
            "sophia_live_session_logout schema=1 status=waited reason={reason} count=2 elapsed_msec=5000"
        );
        assert_eq!(reduced_record(&record), Some(record));
    }
}

#[test]
fn skipped_admission_evidence_is_distinct_from_presentation() {
    for status in ["armed", "committed", "presented", "retry_pixels"] {
        let record = format!(
            "sophia_live_visual_admission schema=1 status={status} transaction=7 surface=3"
        );
        assert_eq!(reduced_record(&record), Some(record));
    }
    assert_eq!(
        reduced_record("sophia_live_visual_admission status=private_text"),
        Some("sophia_live_visual_admission".into())
    );
}

#[test]
fn launch_and_reload_diagnostics_keep_only_bounded_refusal_vocabulary() {
    let record = reduced_record("sophia_application_launch schema=1 status=failed launch_id=19 transaction=22 reason=not_found executable=/secret args=secret env=secret").unwrap();
    assert!(record.contains("reason=not_found"));
    assert!(record.contains("launch_id=19"));
    assert!(!record.contains("secret"));
    for reason in ["prepare", "read"] {
        let record = reduced_record(&format!(
            "sophia_config_reload schema=1 status=rejected reason={reason} error=/private"
        ))
        .unwrap();
        assert!(record.contains(&format!("reason={reason}")));
        assert!(!record.contains("private"));
    }
    assert!(
        !reduced_record("sophia_application_launch reason=unbounded_secret")
            .unwrap()
            .contains("unbounded_secret")
    );
}

#[test]
fn agent_records_keep_what_happened_and_no_name_or_error() {
    for record in [
        "on minutes=15",
        "off reason=logout",
        "off reason=chord",
        "refused client=417 reason=off-or-taken",
        "refused client=unknown reason=not-allowed",
        "launch refused reason=not-listed",
        "action done",
        "action refused reason=busy",
        "close window=000000000000000f",
        "unavailable reason=recipe-never",
        "refused more=7 unrecorded=0",
        "opened window=000000000000000f",
        "input window=000000000000000f kind=key applied",
        "input window=000000000000000f kind=button refused errno=116",
        "config changed effective=next-login",
        "unavailable reason=chord-bound",
    ] {
        for name in ["sophia_agent", "sophia_agent_client", "sophia_agent_input"] {
            let record = format!("{name} schema=1 {record}");
            assert_eq!(reduced_record(&record), Some(record));
        }
    }
    for (record, kept) in [
        ("off reason=changed app=secret", "off reason=changed"),
        ("barred until=next-login app=on", "barred until=next-login"),
        (
            "connected client=417 program=secret",
            "connected client=417",
        ),
        ("launch started app=secret", "launch started"),
        ("action name=done", "action"),
        ("launch failed app=secret error=off", "launch failed"),
        (
            "unavailable reason=wrong-entry (secret on)",
            "unavailable reason=wrong-entry",
        ),
        ("closed window=secret", "closed"),
    ] {
        let kept = format!("sophia_agent schema=1 {kept}");
        assert_eq!(
            reduced_record(&format!("sophia_agent schema=1 {record}")),
            Some(kept)
        );
    }
}

#[test]
fn a_login_without_a_passphrase_prompt_says_why_and_names_nothing() {
    let kept = |record: &str| reduced_record(&format!("sophia_passphrase schema=1 {record}"));
    for record in [
        "enabled",
        "failed",
        "unavailable reason=wrong-entry",
        "unavailable reason=not-registered",
        "unavailable reason=no-recipe",
        "unavailable reason=recipe-not-kept",
        "unavailable reason=no-runtime-directory",
        "unavailable reason=no-socket",
    ] {
        let whole = format!("sophia_passphrase schema=1 {record}");
        assert_eq!(kept(record), Some(whole));
    }
    let failed = Some("sophia_passphrase schema=1 launch failed".into());
    assert_eq!(kept("launch failed error=secret busy"), failed);
}

#[test]
fn catalog_exit_evidence_keeps_outcome_and_exact_origin_without_payload() {
    for success in ["true", "false"] {
        let record = reduced_record(&format!("sophia_catalog_launch schema=1 status=process_exited transaction=3 connection_epoch=4 content_grant_epoch=5 success={success} payload=secret")).unwrap();
        assert!(record.contains("status=process_exited"));
        assert!(record.contains("transaction=3"));
        assert!(record.contains("connection_epoch=4"));
        assert!(record.contains("content_grant_epoch=5"));
        assert!(record.contains(&format!("success={success}")));
        assert!(!record.contains("secret"));
    }
}

#[test]
fn catalog_placement_evidence_retains_exact_surface_and_committed_destination() {
    let text = "sophia_catalog_placement schema=1 status=committed transaction=3 surface=0 surface_generation=2 output=4 output_generation=5 actual_output=4 wm_epoch=6 token=7 title=secret";
    let record = reduced_record(text).unwrap();
    assert!(record.contains("actual_output=4"));
    assert!(record.contains("token=7"));
    assert!(!record.contains("secret"));
}

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        Self(
            std::env::temp_dir().join(format!("sophia-diagnostics-{}-{nonce}", std::process::id())),
        )
    }
    fn store(&self) -> Store {
        Store::open(&self.0, Retention::default()).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn live_owner_selection_failure_and_preservation_survive_new_sessions() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let first = store
        .begin("hagia", std::process::id(), "release_commit=test\n")
        .unwrap();
    assert!(store.begin("hagia", std::process::id(), "").is_err());
    let marker = store.mark(None, "window stopped responding").unwrap();
    assert_eq!(marker.session, first.id);
    store.finish(&first.id, Some(17)).unwrap();
    assert!(store.mark(None, "must select the ended session").is_err());
    assert_eq!(store.select(Some("latest")).unwrap().status, "failed");
    let kept = store.keep(&first.id).unwrap();
    let second = store
        .begin("hagia", std::process::id(), "release_commit=next\n")
        .unwrap();
    assert_eq!(store.select(None).unwrap().id, second.id);
    let result = store.inspect(&first.id, Some(&marker.id)).unwrap();
    assert!(result.manifest.contains("release_commit=test"));
    assert!(result.markers.contains("window stopped responding"));
    assert!(
        fs::read_to_string(kept.join("snapshot"))
            .unwrap()
            .contains("complete=true")
    );
    assert!(kept.join("SHA256SUMS").exists());
}

#[test]
fn dead_owner_and_pid_reuse_are_never_reported_as_live() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let mut child = std::process::Command::new("sleep")
        .arg("60")
        .spawn()
        .unwrap();
    let record = store.begin("test", child.id(), "").unwrap();
    rustix::process::kill_process(
        rustix::process::Pid::from_raw(child.id() as i32).unwrap(),
        rustix::process::Signal::STOP,
    )
    .unwrap();
    assert!(store.mark(None, "owner is stopped").is_ok());
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(
        store.select(Some(&record.id)).unwrap().status,
        "interrupted"
    );
    let marker = store.mark(Some("latest"), "reported after crash").unwrap();
    assert_eq!(marker.session, record.id);
    let manifest = record.path.join("manifest");
    let content = fs::read_to_string(&manifest).unwrap();
    let content = content
        .lines()
        .filter(|l| !l.starts_with("owner_pid=") && !l.starts_with("owner_start_ticks="))
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(
        manifest,
        format!(
            "{content}\nowner_pid={}\nowner_start_ticks=0\n",
            std::process::id()
        ),
    )
    .unwrap();
    assert_eq!(
        store.select(Some(&record.id)).unwrap().status,
        "interrupted"
    );
}

#[test]
fn retention_keeps_active_and_preserved_evidence_but_not_unbounded_daily_copies() {
    let fixture = Fixture::new();
    let store = Store::open(
        &fixture.0,
        Retention {
            finished_sessions: 1,
            bytes: 1024 * 1024,
        },
    )
    .unwrap();
    let first = store.begin("hagia", std::process::id(), "").unwrap();
    store.finish(&first.id, Some(0)).unwrap();
    let kept = store.keep(&first.id).unwrap();
    let second = store.begin("hagia", std::process::id(), "").unwrap();
    store.finish(&second.id, Some(0)).unwrap();
    assert!(!first.path.exists());
    assert!(kept.exists());
    let live = store.begin("hagia", std::process::id(), "").unwrap();
    let tiny = Store::open(
        &fixture.0,
        Retention {
            finished_sessions: 0,
            bytes: 1,
        },
    )
    .unwrap();
    tiny.prune().unwrap();
    assert!(live.path.exists());
    assert!(!second.path.exists());
    assert!(tiny.preserved_bytes().unwrap() > 0);
}

#[test]
fn labels_and_files_do_not_allow_injection_or_follow_links() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let record = store.begin("hagia", std::process::id(), "").unwrap();
    assert!(store.mark(None, "injected\nstatus=passed").is_err());
    assert!(store.mark(None, &"é".repeat(129)).is_err());
    assert!(store.inspect("../outside", None).is_err());
    let outside = fixture.0.join("outside");
    fs::write(&outside, "unchanged").unwrap();
    fs::remove_file(record.path.join("markers.log")).unwrap();
    symlink(&outside, record.path.join("markers.log")).unwrap();
    assert!(store.mark(None, "must fail").is_err());
    assert_eq!(fs::read_to_string(&outside).unwrap(), "unchanged");
    fs::remove_file(record.path.join("markers.log")).unwrap();
    fs::hard_link(&outside, record.path.join("markers.log")).unwrap();
    assert!(store.mark(None, "must also fail").is_err());
    fs::set_permissions(&fixture.0, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(Store::open(&fixture.0, Retention::default()).is_err());
}

#[test]
fn concurrent_markers_remain_distinct_and_ambiguous_sessions_need_selection() {
    let fixture = Fixture::new();
    let store = Arc::new(fixture.store());
    let first = store.begin("one", std::process::id(), "").unwrap();
    let second = store.begin("two", std::process::id(), "").unwrap();
    assert!(store.mark(None, "ambiguous").is_err());
    let threads = (0..8)
        .map(|index| {
            let store = store.clone();
            let id = first.id.clone();
            std::thread::spawn(move || store.mark(Some(&id), &format!("marker {index}")).unwrap())
        })
        .collect::<Vec<_>>();
    let ids = threads
        .into_iter()
        .map(|thread| thread.join().unwrap().id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids.len(), 8);
    assert!(
        store
            .inspect(&second.id, Some(ids.first().unwrap()))
            .is_err()
    );
    assert_eq!(
        store
            .inspect(&first.id, None)
            .unwrap()
            .markers
            .lines()
            .count(),
        8
    );
}

#[test]
fn a_launch_epochs_states_survive_reduction() {
    // These were reduced to a bare transaction number. A held epoch and a
    // layout timeout then read like ordinary progress, and the difference
    // between them -- a four-second launch stall -- had to be inferred from
    // timestamps. The counts say what the epoch waited on and what it excused.
    for record in [
        "sophia_live_resize_epoch schema=2 status=held transaction=11 surfaces=1 deferred=0 timeout_msec=4000",
        "sophia_live_wm schema=1 status=layout_timeout transaction=11 preserved_layout=true rollback_transaction=12 rollback_configures=1 rollback_withdrawn=false",
        "sophia_live_resize_epoch schema=1 status=committed transaction=12 matched_surfaces=1",
        "sophia_live_resize_epoch schema=3 status=visual_armed epoch=12 transaction=15255 surface=4194318 width=1266 height=1398",
        "sophia_live_resize_epoch schema=3 status=queue_aborted epoch=11 rejected_presents=0 recovery_extents=1",
        "sophia_live_visual_candidate schema=1 status=selected transaction=15255 surface=4194318 width=1266 height=1398",
        "sophia_live_surface_admission schema=1 status=frontend_admitted transaction=11 surface=4194318",
    ] {
        assert_eq!(reduced_record(record), Some(record.into()), "{record}");
    }
}

#[test]
fn the_present_scheduler_record_keeps_the_tallies_that_explain_a_paced_client() {
    // These were dropped for ending in no recognised measurement suffix, which
    // left a desktop session able to say it paced an invisible client without
    // saying how often. The counters carry no client, surface or application
    // content: they count the scheduler's own decisions.
    let record = "sophia_live_present_scheduler schema=2 status=complete max_pending_queued=2 max_total_queued=9 present_rejections=31 paced_skips=1873 max_frame_tick_parked=4 frame_tick_overflows=0";
    assert_eq!(reduced_record(record), Some(record.into()));
}

#[test]
fn capture_is_bounded_redacted_and_survives_without_completion_records() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let record = store.begin("capture", std::process::id(), "").unwrap();
    // Simulate a full rolling history without allocating a huge test buffer.
    for segment in 0..4 {
        let path = record.path.join(format!("events.{segment}.log"));
        let file = fs::File::create(&path).unwrap();
        file.set_len(15 * 1024 * 1024).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let capture = Capture::start(&record.path).unwrap();
    capture_line(
        "sophia_shell_component schema=1 status=catalog_failed slot=1 stage=focus cause=wrong_activation reason=private",
    );
    for sequence in 0..1700 {
        capture_line(&format!(
            "sophia_live_resource_sample schema=1 seq={sequence} rss_kib=123"
        ));
        if sequence % 100 == 0 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    capture_line(
        "sophia_live_desktop_profile schema=1 status=loaded generation=4 digest=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa title=private namespace=42 peer_pid=99",
    );
    capture_line(
        "sophia_session_profile schema=1 status=activated role=wm generation=5 digest=bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
    );
    capture_line(
        "sophia_config_reload schema=2 status=applied generation=6 digest=cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
    );
    let ready = "sophia_live_session_startup schema=2 status=ready elapsed_msec=710 surface=true visual_detail=true presented=true outputs_ready=2/2 recovery_attempts=0";
    capture_line(ready);
    capture_line("sophia_live_session_startup schema=2 status=content_ready");
    // Oversized input is counted instead of being allowed to allocate an unbounded queue entry.
    capture_line(&"x".repeat(5000));
    drop(capture);
    // The record that triggered rotation belongs to the newly opened segment.
    assert_eq!(
        fs::metadata(record.path.join("events.1.log"))
            .unwrap()
            .len(),
        15 * 1024 * 1024
    );
    assert!(
        fs::read(record.path.join("events.0.log"))
            .unwrap()
            .starts_with(b"1\t")
    );
    let inspection = store.inspect(&record.id, None).unwrap();
    assert!(inspection.identities.contains("generation=4"));
    assert!(inspection.identities.contains("generation=5"));
    assert!(inspection.identities.contains("generation=6"));
    assert!(inspection.identities.contains(ready));
    assert!(!inspection.identities.contains("status=content_ready"));
    assert!(!inspection.identities.contains("private"));
    assert!(!inspection.identities.contains("peer_pid"));
    assert!(inspection.notable.starts_with("1\t"));
    assert!(inspection.notable.ends_with(
        "\tsophia_shell_component schema=1 status=catalog_failed slot=1 stage=focus cause=wrong_activation\n"
    ));
    let resources = inspection
        .events
        .iter()
        .filter(|line| line.contains("sophia_live_resource_sample "))
        .count();
    let discarded = inspection
        .health
        .lines()
        .find_map(|line| line.strip_prefix("discarded="))
        .unwrap()
        .parse::<usize>()
        .unwrap();
    assert!(resources > 0);
    assert_eq!(resources + discarded, 1701); // resources plus the oversized record
    assert!(inspection.health.contains("recording=stopped"));
    assert!(inspection.health.contains("rotated_bytes=15728640"));
    // An ordinary session's volume is nowhere near one name's share, so the
    // per-name bound must be invisible here. A nonzero count on this workload
    // would mean the share was cutting records it was never meant to reach.
    assert!(inspection.health.contains("suppressed=0\n"));
    assert!(
        !inspection
            .events
            .iter()
            .any(|line| line.contains("sophia_session_record_budget")),
        "nothing was suppressed, so nothing may claim it was"
    );
    assert!(inspection.record.bytes <= 64 * 1024 * 1024);
    assert!(!inspection.health.contains("discarded=0\n"));
    assert!(!record.path.join("outcome").exists());
}

#[test]
fn payload_values_are_not_copied_from_session_records() {
    let record = reduced_record("sophia_event schema=1 title=123 namespace_id=456 xid=789 error=secret uri=https://example.invalid text=hello count=9 status=failed").unwrap();
    assert_eq!(record, "sophia_event schema=1 count=9 status=failed");
    assert!(reduced_record("arbitrary client stdout").is_none());
}

#[test]
fn interaction_records_distinguish_delivery_rejection_and_chrome_without_payloads() {
    let records = [
        "sophia_live_session_input_routing schema=2 keys=stale_focus",
        "sophia_live_session_input_routing schema=2 pointer_button_count=2 pointer_routed_count=0 chrome_event_count=0 lease_wait_count=0 lease_rejected_count=2",
        "sophia_live_session_pointer_batch schema=1 observed_count=2 routed_count=0 suppressed_no_target_count=2 suppressed_policy_count=0",
        "sophia_live_session_pointer_target schema=1 status=button_routed surface=7 generation=42 role=client_positioned",
        "sophia_live_session_pointer_projection schema=1 status=button_routed target=7 epoch=9 projections=1 layers=3 contains=2 under=7:2147483650,5:1 all=7:2147483650,5:1,3:0",
        "sophia_live_session_pointer schema=8 status=button_suppressed reason=no_target count=2",
        "sophia_live_session_pointer schema=2 status=button_routed count=2",
        "sophia_live_session_input_pipeline schema=2 status=key_suppressed reason=no_focus",
        "sophia_live_input_lease schema=1 confirmed=2 rejected=1 released=1 stale=0",
        "sophia_live_input_lease schema=1 status=quarantined reason=release_timeout",
        "sophia_live_input_lease schema=2 status=refused reason=outside_scope",
        "sophia_live_input_lease schema=2 status=refused reason=target_evidence",
        "sophia_live_input_lease schema=2 status=refused reason=binding_timeout",
        "sophia_live_input_lease schema=1 status=release_deferred reason=capacity",
        "sophia_live_explicit_pointer_grab schema=2 status=rejected reason=anchor_admission",
        "sophia_live_explicit_pointer_grab schema=1 deferred=2 cancelled=1",
        "sophia_live_explicit_pointer_grab schema=1 prepared=1 activated=1 released=0 aborted=0 rejected=2",
        "sophia_live_compositor_chrome_set schema=1 status=composed generation=42 eligible_surfaces=2 frames=2 focused_frames=1 unfocused_frames=1 focus_rings=1 primitives=3 clearance=2",
        "sophia_live_compositor_chrome_frame schema=1 generation=42 source=present in_flight=true surface=7 x=-8 y=33 width=1266 height=694 focused=true",
        "sophia_live_session_present schema=5 status=discarded transaction=42 surface=7 outcome=stale_surface baseline_generation=3 current_generation=4",
        "sophia_live_session_present_feedback schema=1 kind=complete transaction=42 routed=true ust=234569038838 msc=19564390",
        "sophia_live_session_present_feedback schema=1 kind=idle transaction=42 routed=true",
    ];
    for record in records {
        let raw = format!(
            "{record} admission=123 namespace=456 xid=789 title=secret pointer_x=10 pointer_y=20 keycode=38 text=secret"
        );
        assert_eq!(reduced_record(&raw).as_deref(), Some(record));
    }
}

#[test]
fn policy_configuration_rejection_retains_bounded_missing_slots() {
    let record = "sophia_live_wm_configuration schema=2 status=rejected reason=unavailable_session_slot catalog_generation=17 missing_slot_count=2 missing_slots=2,7";
    assert_eq!(reduced_record(record).as_deref(), Some(record));
    for invalid in ["", "0", "7,", "-1", "65536", "seven"] {
        let raw = format!(
            "sophia_live_wm_configuration schema=2 status=rejected reason=unavailable_session_slot catalog_generation=17 missing_slot_count=2 missing_slots={invalid}"
        );
        assert_eq!(
            reduced_record(&raw).as_deref(),
            Some(
                "sophia_live_wm_configuration schema=2 status=rejected reason=unavailable_session_slot catalog_generation=17 missing_slot_count=2"
            )
        );
    }
}

#[test]
fn interaction_vocabulary_is_scoped_and_rejects_unbounded_values() {
    for record in [
        "sophia_other status=button_suppressed reason=no_target confirmed=2 prepared=1 frames=2 ust=123 msc=456",
        "sophia_live_input_lease confirmed=secret rejected=-1 released=18446744073709551616 stale=1.5",
        "sophia_live_explicit_pointer_grab prepared=secret status=secret reason=secret",
        "sophia_live_session_pointer status=secret reason=secret",
        "sophia_live_compositor_chrome_set frames=18446744073709551616",
        "sophia_live_compositor_chrome_frame source=secret x=secret y=1.5 focused=maybe",
        "sophia_live_session_present status=secret outcome=secret",
    ] {
        assert_eq!(
            reduced_record(record).as_deref(),
            record.split_whitespace().next()
        );
    }
}

#[test]
fn native_shell_gate_outcomes_survive_sanitization_without_client_payloads() {
    for record in [
        "sophia_live_shell_gpu schema=1 status=granted grant_epoch=7",
        "sophia_live_shell_gpu schema=1 status=revoked grant_epoch=7",
        "sophia_live_shell_content schema=1 status=outputs facts_generation=3 outputs=2",
        "sophia_live_shell_content schema=1 status=presented output=2 candidate_generation=9 presentation_epoch=11 resident_bytes=24576 backing_bytes=24576",
        "sophia_live_shell_content schema=2 status=transport_failed stage=runtime",
        "sophia_live_shell_content schema=1 status=presented output=1 candidate_generation=1 presentation_epoch=1 connection_epoch=2 content_grant_epoch=2",
        "sophia_live_shell_content schema=1 status=outputs facts_generation=1 outputs=2 connection_epoch=2 content_grant_epoch=2",
    ] {
        assert_eq!(
            reduced_record(&format!(
                "{record} title=secret xid=42 payload=private device_path=/dev/dri/renderD128"
            ))
            .as_deref(),
            Some(record)
        );
    }
    for record in [
        "sophia_other status=granted outputs=2",
        "sophia_live_shell_gpu status=private",
        "sophia_live_shell_content status=private outputs=secret",
    ] {
        assert_eq!(
            reduced_record(record).as_deref(),
            record.split_whitespace().next()
        );
    }
}

#[test]
fn actual_atomic_test_outcomes_survive_sanitization_without_payloads() {
    for (status, errno) in [
        ("Submitted", "none"),
        ("WouldBlock", "11"),
        ("Rejected", "22"),
    ] {
        let record = format!(
            "sophia_live_atomic_test schema=1 output=2 scene_generation=91 status={status} errno={errno} request_scope=PageFlip nonblocking=true allow_modeset=false"
        );
        assert_eq!(
            reduced_record(&format!("{record} xid=123 payload=secret error=private")),
            Some(record)
        );
    }
    for record in [
        "sophia_other status=Submitted errno=22 request_scope=PageFlip",
        "sophia_live_atomic_test status=secret errno=private request_scope=unknown",
        "sophia_live_atomic_test errno=-22",
        "sophia_live_atomic_test errno=0",
        "sophia_live_atomic_test errno=2147483648",
    ] {
        assert_eq!(
            reduced_record(record).as_deref(),
            record.split_whitespace().next()
        );
    }
}

#[test]
fn protocol_tally_retains_refusal_classification_without_resource_payloads() {
    for status in ["clean", "compatibility_refusals", "degraded"] {
        let safe = format!(
            "sophia_live_session_protocol_error_tally schema=3 status={status} major=144 minor=30 code=1 count=5 distinct=1 discarded=64 total=69"
        );
        assert_eq!(
            reduced_record(&format!(
                "{safe} xid=123 resource_id=456 namespace_id=789 title=private error=secret payload=hidden"
            ))
            .unwrap(),
            safe
        );
    }
    assert_eq!(
        reduced_record("sophia_other_event major=144 minor=30 code=1 distinct=1 discarded=64 total=69 status=compatibility_refusals").unwrap(),
        "sophia_other_event"
    );
}

#[test]
fn present_feedback_retains_only_known_completion_modes() {
    for mode in ["Copy", "Flip", "Skip", "SuboptimalCopy"] {
        let record = format!(
            "sophia_live_session_present_feedback schema=1 kind=complete transaction=71 routed=true mode={mode} ust=10000 msc=23"
        );
        assert_eq!(
            reduced_record(&format!("{record} window=42 payload=private")),
            Some(record)
        );
        assert_eq!(
            reduced_record(&format!("sophia_other_event mode={mode}")),
            Some("sophia_other_event".to_owned())
        );
    }
    assert_eq!(
        reduced_record("sophia_live_session_present_feedback mode=private"),
        Some("sophia_live_session_present_feedback".to_owned())
    );
}

#[test]
fn paired_layout_observations_survive_without_resource_payloads() {
    let record = "sophia_live_layout_probe schema=1 output=2 scene_generation=91 source_image=817 status=Tested original_status=Rejected alternative_status=Submitted original_errno=22 alternative_errno=none format=875713112 original_modifier=144115188077027331 alternative_modifier=0";
    assert_eq!(
        reduced_record(&format!("{record} xid=123 payload=secret error=private")),
        Some(record.to_owned())
    );
    for stage in ["Atomic", "Framebuffer"] {
        let staged = record.replace("schema=1", &format!("schema=3 original_stage={stage}"));
        assert_eq!(
            reduced_record(&format!("{staged} xid=123 payload=secret error=private")),
            Some(staged)
        );
        assert_eq!(
            reduced_record(&format!("sophia_other_event original_stage={stage}")),
            Some("sophia_other_event".to_owned())
        );
    }
    let refused = "sophia_live_layout_probe schema=3 status=FramebufferRejected original_stage=Framebuffer output=2 scene_generation=91 format=875713112 original_modifier=144115188077027331 original_errno=22";
    assert_eq!(reduced_record(refused), Some(refused.to_owned()));
    for status in ["FramebufferRejectionIneligible", "LayoutMismatch"] {
        let record = format!("sophia_live_layout_probe schema=3 status={status}");
        assert_eq!(reduced_record(&record), Some(record));
    }
    let retired = "sophia_live_layout_probe schema=2 status=RetiredCopy transaction=71 output=2 scene_generation=91 source_image=817 native_generation=9 format=875713112 original_modifier=144115188077027331 alternative_modifier=0";
    assert_eq!(
        reduced_record(&format!("{retired} xid=123 device_path=/private/card")),
        Some(retired.to_owned())
    );
    let matched = "sophia_live_layout_probe schema=2 status=PreferenceMatched transaction=71 output=2 native_generation=9 preference_generation=17 format=875713112 original_modifier=144115188077027331 alternative_modifier=0";
    assert_eq!(
        reduced_record(&format!("{matched} xid=123 device_path=/private/card")),
        Some(matched.to_owned())
    );
    for field in [
        "status=secret",
        "original_stage=secret",
        "original_stage=Unknown",
        "original_stage=Prime",
        "original_stage=framebuffer",
        "original_status=secret",
        "alternative_status=secret",
        "original_errno=-22",
        "alternative_errno=2147483648",
        "source_image=18446744073709551616",
        "source_image=secret",
        "native_generation=secret",
        "preference_generation=18446744073709551616",
        "original_modifier=18446744073709551616",
        "format=4294967296",
    ] {
        assert_eq!(
            reduced_record(&format!("sophia_live_layout_probe {field}")),
            Some("sophia_live_layout_probe".to_owned())
        );
    }
    assert_eq!(
        reduced_record("sophia_other_event source_image=817"),
        Some("sophia_other_event".to_owned())
    );
}

#[test]
fn protocol_tally_classification_rejects_out_of_range_and_nonnumeric_fields() {
    let prefix = "sophia_live_session_protocol_error_tally";
    let maximums = format!(
        "{prefix} major=255 minor=65535 code=255 distinct=64 discarded={} total={}",
        u64::MAX,
        u64::MAX,
    );
    assert_eq!(reduced_record(&maximums).unwrap(), maximums);
    for field in [
        "major=256",
        "minor=65536",
        "code=256",
        "distinct=65",
        "discarded=18446744073709551616",
        "total=18446744073709551616",
        "major=-1",
        "minor=+1",
        "code=0xff",
        "distinct=1.0",
        "discarded=true",
        "total=none",
        "major=",
        "minor=private",
    ] {
        assert_eq!(
            reduced_record(&format!("{prefix} {field}")).unwrap(),
            prefix,
            "rejected field: {field}"
        );
    }
}

#[test]
fn session_failure_records_preserve_safe_phase_and_cause_without_error_payloads() {
    use sophia_session::diagnostics::{SessionFailurePhase, session_failure_record};

    let error: Box<dyn std::error::Error> =
        "persistent session controls did not drain cleanly".into();
    let record = session_failure_record(SessionFailurePhase::ControlDrain, error.as_ref());
    assert_eq!(
        record,
        "sophia_session_failure schema=1 status=failed phase=control_drain failure_code=session_control_drain"
    );
    assert_eq!(reduced_record(&record).unwrap(), record);

    let private = std::io::Error::other("/private/application/document");
    let record = session_failure_record(SessionFailurePhase::Authority, &private);
    assert_eq!(
        record,
        "sophia_session_failure schema=1 status=failed phase=authority failure_code=unclassified"
    );
    assert_eq!(reduced_record(&record).unwrap(), record);
    assert_eq!(
        reduced_record("sophia_session_failure phase=private_document failure_code=private_document error=private_document").unwrap(),
        "sophia_session_failure"
    );
}

#[test]
fn vt_failure_records_retain_the_boundary_and_safe_cause() {
    use sophia_renderer_live::LiveRendererScanoutBufferExportDetail as Detail;
    use sophia_session::diagnostics::failure_code;

    let error = Detail::WorkerDisconnected;
    let record = format!(
        "sophia_live_renderer_handoff schema=1 status=failed phase=export_images failure_code={} retained_count=5 error=private",
        failure_code(&error),
    );
    assert_eq!(
        reduced_record(&record).unwrap(),
        "sophia_live_renderer_handoff schema=1 status=failed phase=export_images failure_code=renderer_worker_disconnected retained_count=5"
    );
    let missing: Box<dyn std::error::Error> =
        "retained scene refers to an unavailable promoted renderer image".into();
    assert_eq!(failure_code(missing.as_ref()), "handoff_missing_image");
    for (message, code) in [
        (
            "public WM projection has no reconciled content placement",
            "wm_missing_reconciled_content",
        ),
        (
            "public WM retained output has no committed content placement",
            "wm_missing_retained_content",
        ),
    ] {
        let error: Box<dyn std::error::Error> = message.into();
        assert_eq!(failure_code(error.as_ref()), code);
        assert_eq!(
            reduced_record(&format!("sophia_session_failure schema=1 status=failed phase=window_management failure_code={code} error=private_document")).unwrap(),
            format!("sophia_session_failure schema=1 status=failed phase=window_management failure_code={code}")
        );
    }
    let private = std::io::Error::other("/private/application/document");
    assert_eq!(failure_code(&private), "unclassified");
    assert_eq!(
        reduced_record("sophia_live_renderer_handoff failure_code=private_document").unwrap(),
        "sophia_live_renderer_handoff"
    );
    for record in [
        "sophia_live_session_quiescence schema=3 status=complete pending_control_count=0",
        "sophia_live_session_quiescence schema=3 status=timed_out pending_control_count=1",
        "sophia_live_session_vt schema=4 status=preparing",
        "sophia_live_input_epoch schema=1 reason=virtual_terminal epoch=3",
        "sophia_live_session_runtime_fatal schema=1 status=detected source=owner_loop action=bounded_cleanup",
        "sophia_live_session_vt schema=6 status=quiesced outcome=forced_detach_timeout",
    ] {
        assert_eq!(reduced_record(record).unwrap(), record);
    }
}

#[test]
fn marker_windows_follow_the_boot_clock_across_wall_clock_changes() {
    let fixture = Fixture::new();
    let store = fixture.store();
    let record = store.begin("clock", std::process::id(), "").unwrap();
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    fs::write(
        record.path.join("markers.log"),
        format!("incident\t1\t200000\t{}\tclock changed\n", boot.trim()),
    )
    .unwrap();
    let event_path = record.path.join("events.0.log");
    fs::write(&event_path, "1\t999999999\t200001\tsophia_test schema=1 count=1\n2\t2\t300000\tsophia_test schema=1 count=2\n").unwrap();
    fs::set_permissions(event_path, fs::Permissions::from_mode(0o600)).unwrap();
    let inspection = store.inspect(&record.id, Some("incident")).unwrap();
    assert_eq!(inspection.events.len(), 1);
    assert!(inspection.events[0].contains("count=1"));
    assert_eq!(inspection.window_start_msec, Some(140000));
    store.finish(&record.id, Some(1)).unwrap();
    let marker = store.mark(Some(&record.id), "reported much later").unwrap();
    fs::write(
        record.path.join("markers.log"),
        format!(
            "{}\t1\t400000\t{}\treported later\n",
            marker.id,
            boot.trim()
        ),
    )
    .unwrap();
    let inspection = store.inspect(&record.id, Some(&marker.id)).unwrap();
    assert_eq!(inspection.events.len(), 1);
    assert!(inspection.events[0].contains("count=2"));
}

#[test]
fn visual_progress_preserves_stages_and_frame_identity_without_payloads() {
    for record in [
        "sophia_live_visual_progress schema=1 status=enabled",
        "sophia_live_visual_progress schema=1 status=content stage=offered transaction=41 surface_token=0123456789abcdef source=dma_present",
        "sophia_live_visual_progress schema=1 status=committed_snapshot surface_token=0123456789abcdef generation=2 source=cpu",
        "sophia_live_visual_progress schema=1 status=head_snapshot output=1 head=2 target_generation=1 enabled=true baseline=false pending=none rendering=cpu:3:none submitted=mixed_present:4:41 presented=retained_mixed:2:none submissions=4 retirements=2 submissions_delta=3 retirements_delta=2 missed_count=3",
        "sophia_live_visual_progress schema=1 status=feedback_ready transaction=41 kind=idle",
        "sophia_live_session_present schema=2 status=retired transaction=41 surface=3 unit_scale=true",
    ] {
        let raw = format!(
            "{record} namespace=1 xid=3 title=secret pixels=secret checksum=123 text=secret"
        );
        assert_eq!(reduced_record(&raw).as_deref(), Some(record));
    }
}

#[test]
fn visual_progress_rejects_unbounded_identity_and_arbitrary_vocabulary() {
    for record in [
        "sophia_live_visual_progress pending=cpu:18446744073709551616:none",
        "sophia_live_visual_progress submitted=mixed_present:4:41:secret",
        "sophia_live_visual_progress pending=secret:4:41 surface_token=secret",
        "sophia_live_visual_progress status=secret stage=secret source=secret kind=secret head=-1",
        "sophia_other pending=cpu:4:none surface_token=0123456789abcdef head=4",
    ] {
        assert_eq!(
            reduced_record(record).as_deref(),
            record.split_whitespace().next()
        );
    }
}

#[test]
fn shell_action_causal_fields_are_scoped_and_bounded() {
    for record in [
        "sophia_shell_action_receipt schema=1 status=issued connection_epoch=1 content_grant_epoch=2 event_id=3 output=4 candidate_generation=5 presentation_epoch=6 target_id=9 target_generation=7 action=8 monotonic_usec=12345 disposition=0",
        "sophia_shell_action_receipt schema=1 status=acknowledged connection_epoch=1 content_grant_epoch=2 event_id=3 output=4 candidate_generation=5 presentation_epoch=6 target_id=9 target_generation=7 action=8 monotonic_usec=12350 disposition=1",
        "sophia_shell_action_cause schema=1 connection_epoch=1 event_id=3 output=4 action=8 activation_serial=9 policy_connection_epoch=10 admission=Admitted",
        "sophia_shell_indicator_state schema=1 connection_epoch=1 indicator_generation=13 output=4 indicator=2 action=8 slot=1 state_bits=1 entries=4",
        "sophia_shell_action_policy schema=1 policy_connection_epoch=10 activation_serial=9 action=8 transaction=11 request_id=12 indicator_generation=13 outcome=Committed",
        "sophia_shell_native_binding schema=1 connection_epoch=1 content_grant_epoch=2 output=3 candidate_generation=4 native_owner=5 native_frame=6 head=7 target_generation=8 heads=2 mode_refresh_millihz=60000",
        "sophia_shell_native_completion schema=1 output=3 native_owner=5 native_frame=6 heads=2 monotonic_usec=12345 timestamp_source=kernel missing_kernel_timestamp=0 drm_timestamp_monotonic=1",
        "sophia_shell_native_completion drm_timestamp_monotonic=0",
        "sophia_shell_content_shutdown schema=1 status=retained connection_epoch=1 content_grant_epoch=2 monotonic_usec=200000 workers_joined=1 settled_candidates=1 active_epochs=0 retired_epochs=1 candidates=0 resources=1 resource_ids=1 transfers=0 allocations=0 permits=0 demands=0 staging_bytes=0 resident_bytes=8 retiring_bytes=0 backing_bytes=8 reserved_resident_bytes=0 reserved_bytes=8 reserved_backing_bytes=8 response_records=0 response_bytes=0 input_records=0 input_bytes=0",
        "sophia_shell_content_sample schema=1 status=active connection_epoch=1 content_grant_epoch=2 monotonic_usec=200000 workers_joined=0 settled_candidates=0 active_epochs=0 retired_epochs=1 candidates=0 resources=1 resource_ids=1 transfers=0 allocations=0 permits=0 demands=0 staging_bytes=0 resident_bytes=8 retiring_bytes=0 backing_bytes=8 reserved_resident_bytes=0 reserved_bytes=8 reserved_backing_bytes=8 response_records=0 response_bytes=0 input_records=0 input_bytes=0",
        "sophia_shell_content_budget schema=1 connection_epoch=1 content_grant_epoch=2 limits_generation=1 max_staging_bytes=8388608 max_resident_bytes=16777216 max_retiring_bytes=16777216 max_live_resources=64 max_resource_ids=128 max_open_transfers=4 max_allocations_total=16 max_open_candidates_total=8 max_pending_candidates_total=8 max_control_records=128 max_input_queue_bytes=131072 max_output_queue_bytes=262144",
    ] {
        assert_eq!(
            reduced_record(&format!("{record} title=secret x=123 payload=456")),
            Some(record.into())
        );
    }
    for record in [
        "sophia_shell_action_receipt status=private monotonic_usec=-1 disposition=3",
        "sophia_shell_action_receipt event_id=18446744073709551616 action=+2",
        "sophia_shell_action_cause status=issued admission=secret target_generation=1",
        "sophia_shell_action_policy outcome=Cancelled event_id=1",
        "sophia_shell_action_cause schema=2",
        "sophia_shell_indicator_state slot=-1 state_bits=18446744073709551616 label=secret",
        "sophia_shell_native_completion event_id=1 monotonic_usec=18446744073709551616",
        "sophia_shell_native_binding native_frame=-1 native_owner=secret",
        "sophia_shell_native_completion timestamp_source=secret missing_kernel_timestamp=2",
        "sophia_shell_native_completion drm_timestamp_monotonic=2",
        "sophia_shell_content_shutdown status=pretend response_bytes=-1 input_records=18446744073709551616 payload=secret",
    ] {
        assert_eq!(
            reduced_record(record).as_deref(),
            record.split_whitespace().next()
        );
    }
}

#[test]
fn content_pointer_cancellation_identity_survives_capture() {
    let line = "sophia_shell_pointer_binding schema=1 status=cancelled reason=target_continuity_lost pressed=false observed_output=2 candidate=15 presentation=9 layout_generation=2 authority_current=true";
    let reduced = reduced_record(line).expect("known diagnostic");
    for field in [
        "status=cancelled",
        "reason=target_continuity_lost",
        "observed_output=2",
        "candidate=15",
        "presentation=9",
    ] {
        assert!(reduced.contains(field), "missing {field}: {reduced}");
    }
}

#[test]
fn allocation_shutdown_capture_preserves_bounded_disposition_and_reason() {
    for record in [
        "sophia_window_allocation_publisher schema=1 status=stopped pending_cancelled=true generation=2",
        "sophia_live_session_quiescence schema=3 status=started reason=logout_complete timeout_msec=2000",
        "sophia_live_session_quiescence schema=3 status=frontend_drained reason=runtime_deadline elapsed_msec=70",
        "sophia_live_session_quiescence schema=3 status=complete outcome_ack_pending=true",
        "sophia_live_session_quiescence schema=3 status=complete outcome_ack_pending=false",
    ] {
        assert_eq!(reduced_record(record).as_deref(), Some(record));
    }
    let reduced = reduced_record(
        "sophia_live_session_quiescence schema=3 reason=private-user-text outcome_ack_pending=other",
    ).unwrap();
    assert!(!reduced.contains("reason="));
    assert!(!reduced.contains("outcome_ack_pending="));
}

#[test]
fn component_gpu_binding_keeps_the_host_observation_without_process_ids() {
    let binding = "sophia_shell_component_gpu_domain schema=1 status=bound protected=true slot=2 connection_epoch=7 content_grant_epoch=8 observation_id=0123456789abcdef0123456789abcdef grant_epoch=7 device_major=226 device_minor=129";
    assert_eq!(
        reduced_record(&format!(
            "{binding} peer_pid=42 supervisor_pid=41 path=/private"
        )),
        Some(binding.into())
    );
    for invalid in [
        "observation_id=0123456789abcdef0123456789abcde",
        "observation_id=0123456789abcdef0123456789abcdef0",
        "observation_id=0123456789abcdef0123456789ABCDEG",
        "status=negotiated protected=private slot=4",
        "grant_epoch=18446744073709551616 device_minor=4294967296",
    ] {
        assert_eq!(
            reduced_record(&format!("sophia_shell_component_gpu_domain {invalid}")),
            Some("sophia_shell_component_gpu_domain".into())
        );
    }
}

#[test]
fn independent_component_evidence_is_bounded_and_payload_free() {
    for record in [
        "sophia_shell_component schema=1 status=negotiated slot=0 role=bar connection_epoch=1 content_grant_epoch=1 revision=6 gpu_mode=direct gpu_grant_epoch=1 device_major=226 device_minor=129",
        "sophia_shell_component schema=1 status=negotiated slot=1 role=application_launcher connection_epoch=2 content_grant_epoch=2 revision=7 gpu_mode=denied gpu_grant_epoch=0 device_major=0 device_minor=0",
        "sophia_shell_components_shutdown schema=1 status=quiescent",
        "sophia_shell_component schema=1 status=retired_presentation connection_epoch=3 content_grant_epoch=3 output=2 output_generation=1 presented_generation=68",
        "sophia_shell_component schema=1 status=service_failed slot=1",
        "sophia_shell_component schema=1 status=service_failed slot=0 connection_epoch=1 content_grant_epoch=1 source=wire stage=idle cause=disconnected",
        "sophia_shell_component schema=1 status=service_failed slot=0 connection_epoch=3 content_grant_epoch=3 source=gpu_binding stage=unavailable cause=evidence",
        "sophia_shell_component schema=1 status=memory_limit_hits slot=0 connection_epoch=1 memory_max_events=194",
        "sophia_shell_component schema=1 status=process_exited slot=0 connection_epoch=1 exit=signal",
        "sophia_shell_component schema=1 status=launch_requested slot=0 connection_epoch=3",
        "sophia_shell_component schema=1 status=negotiating slot=0 connection_epoch=3",
        "sophia_shell_component schema=1 status=negotiation_failed slot=1 connection_epoch=2 content_grant_epoch=2 cause=accept_timeout",
        "sophia_shell_component schema=1 status=negotiation_failed slot=1 cause=attach_timeout",
        "sophia_shell_component schema=1 status=negotiation_failed slot=1 cause=hello_timeout",
        "sophia_shell_component schema=1 status=negotiation_failed slot=1 cause=refusal_ack_timeout",
        "sophia_shell_component schema=1 status=gpu_grant_revoked slot=0 connection_epoch=1 content_grant_epoch=1",
        "sophia_shell_component schema=1 status=process_retired slot=1 connection_epoch=2 content_grant_epoch=2 endpoint_released=true",
        "sophia_shell_component schema=1 status=process_failed slot=1 connection_epoch=2 content_grant_epoch=2",
        "sophia_shell_component_catalog schema=1 status=built generation=1 entries=12",
        "sophia_shell_component_catalog schema=1 status=late generation=1",
        "sophia_shell_component_catalog schema=1 status=incomplete generation=1 unreadable_directories=1",
        "sophia_shell_component_catalog schema=1 status=failed generation=1 cause=scan",
        "sophia_native_launcher schema=1 status=process_started transaction=123",
        "sophia_native_launcher schema=1 status=spawn_failed cause=not_found",
        "sophia_native_launcher schema=1 status=execution_rejected cause=deadline",
        "sophia_native_launcher schema=1 status=execution_rejected cause=verify",
        "sophia_shell_component schema=1 status=negotiated slot=2 role=dock connection_epoch=3 content_grant_epoch=3 revision=8 gpu_mode=direct gpu_grant_epoch=3 device_major=226 device_minor=128",
        "sophia_shell_component schema=1 status=dock_failed slot=2 cause=wrong_grant",
        "sophia_shell_component schema=1 status=image_drain_failed slot=0 cause=transport",
        "sophia_shell_component schema=1 status=catalog_failed slot=1 connection_epoch=2 content_grant_epoch=2 stage=open_request cause=output_unpublished",
        "sophia_shell_component schema=1 status=catalog_failed slot=1 stage=focus cause=wrong_activation",
        "sophia_shell_component schema=1 status=catalog_failed slot=1 stage=close cause=close_unfinished",
        "sophia_shell_component schema=1 status=negotiated slot=3 role=edge revision=10 gpu_mode=denied",
        "sophia_native_launcher schema=1 status=input_failed slot=3",
        "sophia_native_launcher schema=1 status=open_requested output=2 opening=0",
        "sophia_native_launcher schema=1 status=open_refused output=2 cause=pending",
        "sophia_native_launcher schema=1 status=open_sent output=2 opening=7",
        "sophia_native_launcher schema=1 status=open_retried output=2 opening=7",
        "sophia_native_launcher schema=1 status=open_presented output=2 opening=7",
        "sophia_native_launcher schema=1 status=open_dropped output=2 opening=7 cause=already_open",
        "sophia_catalog_launch schema=1 status=process_started transaction=42 cause=persistent connection_epoch=3 content_grant_epoch=3 output=2 event_id=1",
    ] {
        assert_eq!(
            reduced_record(&format!(
                "{record} text=secret reason=private event=private path=/secret"
            )),
            Some(record.into())
        );
    }
    for fields in [
        "status=private",
        "stage=private",
        "cause=private",
        "source=private",
        "exit=42",
        "pending_generation=-1",
        "presented_generation=18446744073709551616",
        "slot=4",
        "slot=-1",
        "revision=65536",
        "role=other",
        "gpu_mode=auto",
        "connection_epoch=18446744073709551616",
        "device_minor=4294967296",
        "device_major=0xE2",
        "entries=32",
    ] {
        assert_eq!(
            reduced_record(&format!("sophia_shell_component {fields}")),
            Some("sophia_shell_component".into())
        );
    }
    assert_eq!(
        reduced_record("sophia_other gpu_mode=direct role=bar slot=0"),
        Some("sophia_other".into())
    );
}

#[test]
fn startup_timings_survive_without_seat_or_process_details() {
    for record in [
        "sophia_live_wm_startup schema=1 launch_usec=407 negotiation_usec=82",
        "sophia_live_session_input_pipeline schema=4 open_usec=605000",
    ] {
        assert_eq!(
            reduced_record(&format!(
                "{record} seat=private executable=/secret open_usec=bad"
            )),
            Some(record.into())
        );
    }
}

#[test]
fn the_scheduler_record_keeps_the_counters_that_explain_its_cadence() {
    // The record carried only its frame interval, because every other field
    // ends in no suffix the measurement filter recognises. A session could
    // therefore say it paced at 8.3ms and not whether it ever achieved that
    // cadence -- so a halving under input load was measurable from outside the
    // session and not attributable from within it.
    let record = concat!(
        "sophia_live_session_scheduler schema=2 authority_batches=1200 ",
        "cpu_compositions=600 coalesced_batches=40 cadence_deferred_batches=300 ",
        "cadence_repaints=590 frame_interval_usec=8333 merged_batches=80 max_merge_run=12"
    );
    assert_eq!(reduced_record(record), Some(record.into()));

    // These are tallies of the owner loop's own turns. Nothing identifying may
    // ride alongside them.
    assert_eq!(
        reduced_record(&format!("{record} title=secret xid=9 payload=1")),
        Some(record.into())
    );

    // The owner timing record pairs with it and already survives on suffixes;
    // pinned here so the pair stays readable together.
    let timing = "sophia_live_owner_timing schema=2 status=complete max_child_reap_msec=3 max_input_phase_msec=14";
    assert_eq!(reduced_record(timing), Some(timing.into()));
}

#[test]
fn the_periodic_cadence_sample_survives_reduction_whole() {
    // Emitted every five seconds beside the resource gauges, so a live session
    // can be asked whether it is meeting its pacing. The completion record
    // answers the same question only once the session has ended, which is no
    // use while a client is visibly halving in front of you.
    let sample = concat!(
        "sophia_live_cadence_sample schema=2 uptime_msec=30000 frame_interval_usec=8333 ",
        "cadence_repaints=3400 cadence_deferred_batches=120 merged_batches=88 ",
        "max_input_phase_msec=4 pointer_routed_count=900 pointer_button_count=12 ",
        "pointer_axis_count=310"
    );
    assert_eq!(reduced_record(sample), Some(sample.into()));
    assert_eq!(
        reduced_record(&format!(
            "{sample} title=secret xid=7 pointer_x=10 axis_delta=120 surface_title=secret"
        )),
        Some(sample.into())
    );
}

#[test]
fn xtest_records_keep_admission_and_what_was_injected() {
    for record in [
        "sophia_live_session_xtest schema=1 status=admitted group=3",
        "sophia_live_session_xtest schema=1 status=absent group=3",
        "sophia_live_session_xtest schema=1 status=complete admitted=true issued=2 denied=1 injected_keys=14 injected_buttons=2 injected_motions=5 refused=0",
    ] {
        assert_eq!(
            reduced_record(&format!("{record} client=secret path=/tmp/x")),
            Some(record.into()),
            "{record}"
        );
    }
    // A word the vocabulary does not know, or a count that is not one, is
    // reduced to the name rather than carried as it came.
    assert_eq!(
        reduced_record("sophia_live_session_xtest status=private_text injected_keys=-1"),
        Some("sophia_live_session_xtest".into())
    );
}

/// The selection counts survive reduction: they are wire-opcode tallies, not
/// contents. Before this the retained record kept only its schema and status,
/// so an installed session could not say whether a selection was ever taken.
#[test]
fn the_selection_record_keeps_its_counts_and_nothing_else() {
    let record = "sophia_live_selection schema=1 status=complete owner_changes=1 conversions=2 content=redacted";
    assert_eq!(reduced_record(record).unwrap(), record);
    assert_eq!(
        reduced_record("sophia_live_selection schema=1 status=complete owner_changes=1 bytes=SECRET conversions=x").unwrap(),
        "sophia_live_selection schema=1 status=complete owner_changes=1"
    );
}

#[test]
fn the_client_output_ending_keeps_its_cause_and_its_numbers() {
    // The two bounds of t165 end a connection with one record each; a
    // retained log has to say which bound, for which client, and by how
    // much, or the next flooding client is invisible again.
    for record in [
        "sophia_x11_client_output schema=1 status=ended cause=saturated client=7 outstanding_bytes=16777248 limit_bytes=16777216",
        "sophia_x11_client_output schema=1 status=ended cause=silent client=7 outstanding_bytes=4096 silence_msec=6012 allowance_msec=6000",
    ] {
        assert_eq!(reduced_record(record).as_deref(), Some(record), "{record}");
    }
    let reduced = reduced_record(
        "sophia_x11_client_output schema=1 status=ended cause=whim client=7 payload=secret",
    )
    .unwrap();
    assert_eq!(
        reduced,
        "sophia_x11_client_output schema=1 status=ended client=7"
    );
}

#[test]
fn an_attached_shared_memory_file_keeps_its_size_and_whether_it_seals() {
    for sealable in [true, false] {
        let record = format!(
            "sophia_x11_shm_attach_fd schema=1 status=attached sealable={sealable} size=8294400 client=7"
        );
        assert_eq!(reduced_record(&record).as_deref(), Some(record.as_str()));
    }
}

#[test]
fn a_refused_fence_keeps_its_reason_and_its_client() {
    for cause in ["too_small", "cannot_seal", "cannot_map"] {
        let record =
            format!("sophia_x11_dri3_fence schema=1 status=refused cause={cause} client=7");
        assert_eq!(reduced_record(&record).as_deref(), Some(record.as_str()));
    }
    assert_eq!(
        reduced_record(
            "sophia_x11_dri3_fence schema=1 status=refused cause=whim client=7 name=secret"
        )
        .as_deref(),
        Some("sophia_x11_dri3_fence schema=1 status=refused client=7")
    );
}

/// It ends the login, so the record that stays must say which failure it was.
#[test]
#[cfg(feature = "native-session")]
fn a_page_flip_that_never_came_has_a_name() {
    use sophia_session::diagnostics::{SessionFailurePhase, session_failure_record};
    let error: Box<dyn std::error::Error> = sophia_backend_live::LivePageFlipHardStall {
        head: sophia_engine::RenderHeadId::from_raw(1),
        retirements: 8,
    }
    .into();
    assert_eq!(
        error.to_string(),
        "native page flip exceeded the 10000 ms hard-stall boundary on head 1 after 8 retirements"
    );
    let record = session_failure_record(SessionFailurePhase::Authority, error.as_ref());
    assert!(record.ends_with(" phase=authority failure_code=page_flip_hard_stall"));
    let kept = reduced_record(&record).unwrap();
    assert!(kept.contains("failure_code=page_flip_hard_stall"), "{kept}");
}

#[test]
#[cfg(feature = "native-session")]
fn preview_recovery_failures_keep_compiler_owned_codes_without_image_text() {
    use sophia_backend_live::LivePreviewImageRefusal as R;
    use sophia_renderer_live::{LiveRendererImageId, LiveRendererScanoutBufferExportDetail as D};
    use sophia_session::diagnostics::failure_code;
    let image = LiveRendererImageId::from_raw(987654321);
    for (error, expected) in [
        (R::Pending { image }, "preview_image_pending"),
        (R::Missing { image }, "preview_image_missing"),
        (R::CrossDevice { image }, "preview_image_cross_device"),
        (
            R::Renderer {
                image,
                detail: D::InvalidRendererImageId,
            },
            "renderer_invalid_renderer_image_id",
        ),
        (
            R::Renderer {
                image,
                detail: D::WorkerStalled,
            },
            "renderer_worker_stalled",
        ),
        (
            R::Renderer {
                image,
                detail: D::EglContextUnavailable,
            },
            "renderer_egl_context_unavailable",
        ),
    ] {
        assert_eq!(failure_code(&error), expected);
        assert!(!error.to_string().contains("987654321"));
        let record = format!(
            "sophia_session_failure schema=1 status=failed phase=lifecycle failure_code={expected} error={error:?}"
        );
        let reduced = reduced_record(&record).unwrap();
        assert!(reduced.contains(&format!("failure_code={expected}")));
        assert!(!reduced.contains("987654321"));
    }
    for message in [
        "preview recovery already owns this output",
        "preview replacement does not own the withdrawn output",
        "preview recovery could not transfer its unsubmitted frame mapping",
        "preview recovery lost its exact failure owner",
        "preview recovery found a conflicting shell retirement claim",
        "preview recovery display list invalid",
    ] {
        let error: Box<dyn std::error::Error> = message.into();
        assert_eq!(failure_code(error.as_ref()), "preview_recovery_invariant");
    }
    let private = std::io::Error::other("preview recovery /private/client-title");
    assert_eq!(failure_code(&private), "unclassified");
}

/// The `--verbose` pointer route lines are for the terminal. Retained evidence
/// must keep none of it.
#[test]
fn verbose_pointer_route_lines_leave_nothing_in_retained_evidence() {
    for record in [
        "verbose_pointer_route origin=physical serial=9 choice=hit outcome=Routed global=40.0,30.0 surface=11 local=4.0,3.0",
        "verbose_pointer_route origin=synthetic choice=miss_planned_fallback global=250.0,10.0 surface=201 local=7.0,8.0",
        "verbose_x11_pointer_route status=admitted delivery=1 origin=Physical surface=11 global=40.0,30.0 local=4.0,3.0",
        "verbose_x11_pointer_recipient delivery=1 client=7 revoked=false",
    ] {
        // Not a `sophia_` record, so the filter refuses the whole line.
        assert_eq!(reduced_record(record), None);
    }
}
